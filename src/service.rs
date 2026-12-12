use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::visit_mut::{self, VisitMut};
use syn::{
    Block, Expr, FnArg, Ident, ImplItem, ImplItemFn, ItemFn, ItemImpl, LitStr, Pat, Result,
    ReturnType, Stmt, Token, Type, Visibility,
};

struct AuditArgs {
    action: String,
    skip: Vec<String>,
}

impl Parse for AuditArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let action_lit: LitStr = input.parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                "#[audit] membutuhkan nama aksi, misalnya #[audit(\"post.publish\")]",
            )
        })?;
        let mut skip = Vec::new();
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "skip" {
                let lit: LitStr = input.parse()?;
                skip.extend(
                    lit.value()
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                );
            } else {
                return Err(syn::Error::new_spanned(
                    key,
                    "argumen #[audit] tidak dikenal; gunakan `skip = \"password,token\"`",
                ));
            }
        }
        Ok(Self {
            action: action_lit.value(),
            skip,
        })
    }
}

struct ServiceReturnWrapVisitor;

impl VisitMut for ServiceReturnWrapVisitor {
    fn visit_expr_closure_mut(&mut self, _node: &mut syn::ExprClosure) {}
    fn visit_expr_async_mut(&mut self, _node: &mut syn::ExprAsync) {}
    fn visit_item_fn_mut(&mut self, _node: &mut ItemFn) {}

    fn visit_expr_return_mut(&mut self, node: &mut syn::ExprReturn) {
        visit_mut::visit_expr_return_mut(self, node);
        let inner = match node.expr.take() {
            Some(expr) => quote!({ #expr }),
            None => quote!(()),
        };
        node.expr = Some(syn::parse_quote!(
            ::pakem::__private::IntoReply::into_reply(#inner)
        ));
    }
}

fn is_reply_or_default(ret: &ReturnType) -> bool {
    match ret {
        ReturnType::Default => true,
        ReturnType::Type(_, ty) => match ty.as_ref() {
            Type::Path(tp) => tp
                .path
                .segments
                .last()
                .is_some_and(|seg| seg.ident == "Reply"),
            _ => false,
        },
    }
}

fn wrap_reply_block(block: &mut Block) {
    let mut visitor = ServiceReturnWrapVisitor;
    for stmt in &mut block.stmts {
        visitor.visit_stmt_mut(stmt);
    }
    if matches!(block.stmts.last(), Some(Stmt::Expr(_, None))) {
        if let Some(Stmt::Expr(last_expr, None)) = block.stmts.pop() {
            let wrapped: Expr = syn::parse_quote!(
                ::pakem::__private::IntoReply::into_reply({ #last_expr })
            );
            block.stmts.push(Stmt::Expr(wrapped, None));
        }
    } else {
        let unit_reply: Expr = syn::parse_quote!(
            ::pakem::__private::IntoReply::into_reply(())
        );
        block.stmts.push(Stmt::Expr(unit_reply, None));
    }
}

fn validate_service_method(method: &ImplItemFn, kind_label: &str) -> Result<Vec<Ident>> {
    if !matches!(method.vis, Visibility::Public(_)) {
        return Err(syn::Error::new_spanned(
            &method.sig.ident,
            format!("metode {} harus pub", kind_label),
        ));
    }
    if method.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            &method.sig.ident,
            format!("metode {} harus async fn", kind_label),
        ));
    }
    let mut param_idents = Vec::new();
    for arg in &method.sig.inputs {
        let FnArg::Typed(pat_type) = arg else {
            return Err(syn::Error::new_spanned(
                arg,
                format!(
                    "metode {} tidak boleh memakai self; tulis sebagai fungsi asosiasi",
                    kind_label
                ),
            ));
        };
        let Pat::Ident(pat_ident) = pat_type.pat.as_ref() else {
            return Err(syn::Error::new_spanned(
                &pat_type.pat,
                format!("parameter {} harus berupa nama biasa, bukan pola", kind_label),
            ));
        };
        param_idents.push(pat_ident.ident.clone());
    }
    Ok(param_idents)
}

pub fn expand_service(
    attr: TokenStream2,
    item: TokenStream2,
    kind_label: &str,
) -> Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(
            attr,
            format!("#[{}] tidak menerima argumen", kind_label),
        ));
    }

    let mut item_impl: ItemImpl = syn::parse2(item)?;
    if !item_impl.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item_impl.generics,
            format!("{} tidak mendukung generic pada impl di v1", kind_label),
        ));
    }
    if let Some((_, trait_path, _)) = &item_impl.trait_ {
        return Err(syn::Error::new_spanned(
            trait_path,
            format!("#[{}] hanya berlaku pada inherent impl", kind_label),
        ));
    }

    let self_ty = &item_impl.self_ty;
    let ty_name = match self_ty.as_ref() {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_else(|| kind_label.to_string()),
        _ => kind_label.to_string(),
    };

    for impl_item in &mut item_impl.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };

        let param_idents = validate_service_method(method, kind_label)?;

        let mut use_tx = false;
        let mut audit_spec: Option<AuditArgs> = None;
        let mut kept_attrs = Vec::new();

        for a in method.attrs.drain(..) {
            if let Some(ident) = a.path().get_ident() {
                if ident == "transactional" {
                    use_tx = true;
                    continue;
                }
                if ident == "audit" {
                    let parsed: AuditArgs = a.parse_args()?;
                    audit_spec = Some(parsed);
                    continue;
                }
            }
            kept_attrs.push(a);
        }
        method.attrs = kept_attrs;

        if is_reply_or_default(&method.sig.output) {
            wrap_reply_block(&mut method.block);
            if matches!(method.sig.output, ReturnType::Default) {
                method.sig.output = syn::parse_quote!(-> ::pakem::__private::Reply);
            }
        }

        let span_label = format!("{}::{}", ty_name, method.sig.ident);
        let original_block = &method.block;

        let audit_payload_build = if audit_spec.is_some() {
            let entries: Vec<TokenStream2> = param_idents
                .iter()
                .map(|p| {
                    let p_str = p.to_string();
                    quote! {
                        __audit_map.insert(
                            ::std::string::String::from(#p_str),
                            ::pakem::serde_json::to_value(&#p).unwrap_or(::pakem::serde_json::Value::Null),
                        );
                    }
                })
                .collect();
            quote! {
                let __audit_payload = {
                    let mut __audit_map = ::pakem::serde_json::Map::new();
                    #(#entries)*
                    ::pakem::serde_json::Value::Object(__audit_map)
                };
            }
        } else {
            quote!()
        };

        let exec_expr = if use_tx {
            quote! {
                ::pakem::__private::run_transactional(|| async move #original_block).await
            }
        } else {
            quote! {
                async move #original_block.await
            }
        };

        let after_exec = match audit_spec {
            Some(ref spec) => {
                let action = &spec.action;
                let skip = &spec.skip;
                quote! {
                    #audit_payload_build
                    let __res = {
                        let _span = ::pakem::__private::tracing::info_span!(#span_label);
                        #exec_expr
                    };
                    if __res.is_ok() {
                        ::pakem::__private::record_audit(
                            #action,
                            #ty_name,
                            __audit_payload,
                            &[#(#skip),*],
                        ).await;
                    }
                    __res
                }
            }
            None => quote! {
                let _span = ::pakem::__private::tracing::info_span!(#span_label);
                #exec_expr
            },
        };

        method.block = syn::parse_quote!({ #after_exec });
    }

    Ok(quote!(#item_impl))
}

pub fn expand_transactional_standalone(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    if !attr.is_empty() {
        return Err(syn::Error::new_spanned(
            attr,
            "#[transactional] tidak menerima argumen pada v1",
        ));
    }
    let mut func: ItemFn = syn::parse2(item)?;
    if func.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            &func.sig.ident,
            "#[transactional] hanya berlaku pada async fn",
        ));
    }
    let body = &func.block;
    func.block = syn::parse_quote!({
        ::pakem::__private::run_transactional(|| async move #body).await
    });
    Ok(quote!(#func))
}

pub fn expand_audit_standalone(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    let spec: AuditArgs = syn::parse2(attr)?;
    let mut func: ItemFn = syn::parse2(item)?;
    if func.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            &func.sig.ident,
            "#[audit] hanya berlaku pada async fn",
        ));
    }
    let fn_name = func.sig.ident.to_string();
    let action = &spec.action;
    let skip = &spec.skip;
    let body = &func.block;
    func.block = syn::parse_quote!({
        let __res = async move #body.await;
        if __res.is_ok() {
            ::pakem::__private::record_audit(
                #action,
                #fn_name,
                ::pakem::serde_json::Value::Null,
                &[#(#skip),*],
            ).await;
        }
        __res
    });
    Ok(quote!(#func))
}

#[cfg(test)]
mod tests {
    use super::expand_service;
    use quote::quote;

    #[test]
    fn wp6_service_contract_errors_indonesian() {
        let err_priv = expand_service(
            quote!(),
            quote!(impl S { async fn run() -> Reply { () } }),
            "service",
        )
        .unwrap_err()
        .to_string();
        assert!(err_priv.contains("metode service harus pub"));

        let err_sync = expand_service(
            quote!(),
            quote!(impl S { pub fn run() -> Reply { () } }),
            "service",
        )
        .unwrap_err()
        .to_string();
        assert!(err_sync.contains("metode service harus async fn"));

        let err_self = expand_service(
            quote!(),
            quote!(impl S { pub async fn run(&self) -> Reply { () } }),
            "service",
        )
        .unwrap_err()
        .to_string();
        assert!(err_self.contains("metode service tidak boleh memakai self"));
    }
}
