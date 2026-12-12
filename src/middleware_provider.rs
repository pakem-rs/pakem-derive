use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::visit_mut::{self, VisitMut};
use syn::{FnArg, ImplItem, ItemFn, ItemImpl, Pat, Path, Result, ReturnType, Type, Visibility};

struct NextPathRewriter;

impl VisitMut for NextPathRewriter {
    fn visit_path_mut(&mut self, node: &mut Path) {
        if node.leading_colon.is_none()
            && node.segments.first().is_some_and(|s| s.ident == "Next")
        {
            let rest: Vec<_> = node.segments.iter().skip(1).cloned().collect();
            let new_path: Path = if rest.is_empty() {
                syn::parse_quote!(::pakem::__private::MiddlewareNext)
            } else {
                syn::parse_quote!(::pakem::__private::MiddlewareNext::#(#rest)::*)
            };
            *node = new_path;
            return;
        }
        visit_mut::visit_path_mut(self, node);
    }
}

pub fn expand_middleware(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(
            attr,
            "#[middleware] tidak menerima argumen",
        ));
    }
    let mut func: ItemFn = syn::parse2(item)?;
    if !matches!(func.vis, Visibility::Public(_)) {
        return Err(syn::Error::new_spanned(
            &func.sig.ident,
            "fungsi #[middleware] harus pub",
        ));
    }
    if func.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            &func.sig.ident,
            "fungsi #[middleware] harus async fn",
        ));
    }
    let ret_ok = match &func.sig.output {
        ReturnType::Type(_, ty) => matches!(
            ty.as_ref(),
            Type::Path(tp) if tp.path.segments.last().is_some_and(|s| s.ident == "Next" || s.ident == "MiddlewareNext")
        ),
        ReturnType::Default => false,
    };
    if !ret_ok {
        return Err(syn::Error::new_spanned(
            &func.sig.output,
            "fungsi #[middleware] harus mengembalikan `Next`",
        ));
    }

    let mut ctx_param = None;
    for arg in &func.sig.inputs {
        let FnArg::Typed(pat_type) = arg else {
            return Err(syn::Error::new_spanned(
                arg,
                "fungsi #[middleware] tidak boleh memakai self",
            ));
        };
        let Pat::Ident(pat_ident) = pat_type.pat.as_ref() else {
            return Err(syn::Error::new_spanned(
                &pat_type.pat,
                "parameter middleware harus berupa nama biasa, bukan pola",
            ));
        };
        ctx_param = Some(pat_ident.ident.clone());
    }

    let mut rewriter = NextPathRewriter;
    rewriter.visit_block_mut(&mut func.block);

    let fn_ident = &func.sig.ident;
    let inner_ident = format_ident!("__pakem_mw_{}", fn_ident);
    let vis = &func.vis;
    let attrs = &func.attrs;
    let body = &func.block;
    let ctx_binding = match ctx_param {
        Some(id) => quote!(#id: ::pakem::__private::Ctx),
        None => quote!(_ctx: ::pakem::__private::Ctx),
    };

    Ok(quote! {
        #[allow(non_snake_case)]
        async fn #inner_ident(#ctx_binding) -> ::pakem::__private::MiddlewareNext #body

        #(#attrs)*
        #vis async fn #fn_ident(
            ::pakem::__private::State(__pakem_state): ::pakem::__private::State<::pakem::__private::AppState>,
            mut __pakem_req: ::axum::extract::Request,
            __pakem_next: ::pakem::__private::AxumNext,
        ) -> ::pakem::__private::Response {
            let __pakem_ctx = ::pakem::__private::build_middleware_ctx(&mut __pakem_req, &__pakem_state).await;
            match #inner_ident(__pakem_ctx).await {
                ::pakem::__private::MiddlewareNext::Continue => __pakem_next.run(__pakem_req).await,
                ::pakem::__private::MiddlewareNext::Deny(code, msg) => {
                    ::pakem::__private::MiddlewareNext::into_deny_response(code, msg)
                }
            }
        }
    })
}

pub fn expand_provider(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(
            attr,
            "#[provider] tidak menerima argumen",
        ));
    }
    let mut item_impl: ItemImpl = syn::parse2(item)?;
    if !item_impl.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item_impl.generics,
            "provider tidak mendukung generic pada impl di v1",
        ));
    }
    if let Some((_, trait_path, _)) = &item_impl.trait_ {
        return Err(syn::Error::new_spanned(
            trait_path,
            "#[provider] hanya berlaku pada inherent impl",
        ));
    }

    let self_ty = &item_impl.self_ty;
    let mut has_register = false;
    let mut has_boot = false;

    for impl_item in &mut item_impl.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };
        let m_name = method.sig.ident.to_string();
        if m_name != "register" && m_name != "boot" {
            return Err(syn::Error::new_spanned(
                &method.sig.ident,
                "#[provider] hanya mendukung metode `register` dan `boot`",
            ));
        }
        if !matches!(method.vis, Visibility::Public(_)) {
            return Err(syn::Error::new_spanned(
                &method.sig.ident,
                "metode provider harus pub",
            ));
        }
        if method.sig.asyncness.is_some() {
            return Err(syn::Error::new_spanned(
                &method.sig.ident,
                "metode provider harus fungsi sinkron (`pub fn`), bukan async",
            ));
        }
        if method.sig.inputs.len() != 1 {
            return Err(syn::Error::new_spanned(
                &method.sig.inputs,
                "metode provider harus menerima tepat satu parameter `app: &mut App` atau `app: App`",
            ));
        }
        if let Some(FnArg::Typed(pat_type)) = method.sig.inputs.first_mut() {
            // Normalkan tipe parameter ke `&mut ::pakem::__private::App` agar `app.resource(...)` & `app.middleware(...)` mulus
            pat_type.ty = syn::parse_quote!(&mut ::pakem::__private::App);
        } else {
            return Err(syn::Error::new_spanned(
                &method.sig.inputs,
                "metode provider tidak boleh memakai self; tulis sebagai fungsi asosiasi",
            ));
        }
        if m_name == "register" {
            has_register = true;
        } else {
            has_boot = true;
        }
    }

    let reg_fn = if has_register {
        quote!(#self_ty::register)
    } else {
        quote!(|_: &mut ::pakem::__private::App| {})
    };
    let boot_fn = if has_boot {
        quote!(#self_ty::boot)
    } else {
        quote!(|_: &mut ::pakem::__private::App| {})
    };

    Ok(quote! {
        #item_impl

        ::pakem::__private::inventory::submit! {
            ::pakem::__private::ProviderEntry::new(stringify!(#self_ty), #reg_fn, #boot_fn)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{expand_middleware, expand_provider};
    use quote::quote;

    #[test]
    fn wp7_middleware_and_provider_contract_errors_indonesian() {
        let err_mw_sync = expand_middleware(
            quote!(),
            quote!(pub fn only_admin(ctx: Ctx) -> Next { Next::continue_() }),
        )
        .unwrap_err()
        .to_string();
        assert!(err_mw_sync.contains("async fn"));

        let err_mw_ret = expand_middleware(
            quote!(),
            quote!(pub async fn only_admin(ctx: Ctx) -> i32 { 1 }),
        )
        .unwrap_err()
        .to_string();
        assert!(err_mw_ret.contains("`Next`"));

        let err_prov_method = expand_provider(
            quote!(),
            quote!(impl P { pub fn helper(app: App) {} }),
        )
        .unwrap_err()
        .to_string();
        assert!(err_prov_method.contains("register") && err_prov_method.contains("boot"));
    }
}
