use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use std::collections::{HashMap, HashSet};
use syn::parse::{Parse, ParseStream};
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Attribute, Block, Expr, FnArg, Ident, ImplItem, ImplItemFn, ItemFn, ItemImpl, Lit, LitInt,
    LitStr, Pat, Result, ReturnType, Stmt, Token, Type, Visibility, bracketed,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Verb {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Verb {
    fn from_ident(ident: &Ident) -> Option<Self> {
        if ident == "get" {
            Some(Self::Get)
        } else if ident == "post" {
            Some(Self::Post)
        } else if ident == "put" {
            Some(Self::Put)
        } else if ident == "patch" {
            Some(Self::Patch)
        } else if ident == "delete" {
            Some(Self::Delete)
        } else {
            None
        }
    }

    fn as_variant_tokens(self) -> TokenStream2 {
        match self {
            Self::Get => quote!(::pakem::__private::HttpMethod::Get),
            Self::Post => quote!(::pakem::__private::HttpMethod::Post),
            Self::Put => quote!(::pakem::__private::HttpMethod::Put),
            Self::Patch => quote!(::pakem::__private::HttpMethod::Patch),
            Self::Delete => quote!(::pakem::__private::HttpMethod::Delete),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

#[derive(Default)]
struct ControllerArgs {
    prefix: Option<String>,
    mode: Option<bool>, // Some(true) = Web, Some(false) = Api
    middleware: Vec<String>,
    resource: Option<String>,
}

impl Parse for ControllerArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut args = ControllerArgs::default();
        while !input.is_empty() {
            if input.peek(LitStr) {
                let lit: LitStr = input.parse()?;
                if args.prefix.is_some() {
                    return Err(syn::Error::new_spanned(
                        lit,
                        "prefix controller hanya boleh ditulis satu kali",
                    ));
                }
                args.prefix = Some(lit.value());
            } else if input.peek(Ident) {
                let key: Ident = input.parse()?;
                if key == "api" {
                    args.mode = Some(false);
                } else if key == "web" {
                    args.mode = Some(true);
                } else if key == "middleware" {
                    input.parse::<Token![=]>()?;
                    args.middleware = parse_str_array(input)?;
                } else if key == "resource" {
                    input.parse::<Token![=]>()?;
                    let lit: LitStr = input.parse()?;
                    args.resource = Some(lit.value());
                } else {
                    return Err(syn::Error::new_spanned(
                        key,
                        "argumen #[controller] tidak dikenal; gunakan \"/prefix\", api, web, middleware = [...], atau resource = \"...\"",
                    ));
                }
            } else {
                return Err(input.error("argumen #[controller] tidak valid"));
            }

            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else {
                break;
            }
        }
        Ok(args)
    }
}

struct RouteAttrArgs {
    path: String,
    name: Option<String>,
    status: u16,
    middleware: Vec<String>,
}

impl Parse for RouteAttrArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let path_lit: LitStr = input.parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                "atribut route harus diawali string path, misalnya #[get(\"/\")]",
            )
        })?;
        let mut out = RouteAttrArgs {
            path: path_lit.value(),
            name: None,
            status: 200,
            middleware: Vec::new(),
        };

        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "name" {
                let lit: LitStr = input.parse()?;
                out.name = Some(lit.value());
            } else if key == "status" {
                let lit: LitInt = input.parse().map_err(|e| {
                    syn::Error::new(e.span(), "status harus berupa angka HTTP yang valid")
                })?;
                let code = lit.base10_parse::<u16>().map_err(|_| {
                    syn::Error::new_spanned(&lit, "status harus berupa angka HTTP yang valid")
                })?;
                if !(100..=599).contains(&code) {
                    return Err(syn::Error::new_spanned(
                        lit,
                        "status harus berupa angka HTTP yang valid",
                    ));
                }
                out.status = code;
            } else if key == "middleware" {
                out.middleware = parse_str_array(input)?;
            } else {
                return Err(syn::Error::new_spanned(
                    key,
                    "argumen atribut route tidak dikenal; gunakan name, status, atau middleware",
                ));
            }
        }

        Ok(out)
    }
}

struct AuthorizeArgs {
    perms: Vec<String>,
}

impl Parse for AuthorizeArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut perms = Vec::new();
        while !input.is_empty() {
            let lit: LitStr = input.parse()?;
            perms.push(lit.value());
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else {
                break;
            }
        }
        if perms.is_empty() {
            return Err(syn::Error::new(
                input.span(),
                "#[authorize] membutuhkan minimal satu izin, misalnya #[authorize(\"posts.create\")]",
            ));
        }
        Ok(Self { perms })
    }
}

struct CanArgs {
    ability: String,
    target: Ident,
}

impl Parse for CanArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let ability_lit: LitStr = input.parse()?;
        input.parse::<Token![,]>()?;
        let target: Ident = input.parse()?;
        Ok(Self {
            ability: ability_lit.value(),
            target,
        })
    }
}

fn parse_str_array(input: ParseStream) -> Result<Vec<String>> {
    let content;
    bracketed!(content in input);
    let mut items = Vec::new();
    while !content.is_empty() {
        let lit: LitStr = content.parse()?;
        items.push(lit.value());
        if content.peek(Token![,]) {
            content.parse::<Token![,]>()?;
        } else {
            break;
        }
    }
    Ok(items)
}

struct ReturnWrapVisitor;

impl VisitMut for ReturnWrapVisitor {
    fn visit_expr_closure_mut(&mut self, _node: &mut syn::ExprClosure) {
        // Jangan sentuh return di dalam closure
    }

    fn visit_expr_async_mut(&mut self, _node: &mut syn::ExprAsync) {
        // Jangan sentuh return di dalam async block terpisah
    }

    fn visit_item_fn_mut(&mut self, _node: &mut ItemFn) {
        // Jangan sentuh fungsi bersarang
    }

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

fn wrap_method_body(block: &mut Block) {
    let mut visitor = ReturnWrapVisitor;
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

fn is_reply_return_type(ret: &ReturnType) -> bool {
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

fn extract_path_placeholders(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        if let Some(end) = after.find('}') {
            let name = after[..end].trim();
            if !name.is_empty() {
                out.push(name.to_string());
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn singularize_resource(resource: &str) -> String {
    let trimmed = resource.trim().trim_matches('/');
    let last = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if let Some(stem) = last.strip_suffix("ies") {
        format!("{}y", stem)
    } else if let Some(stem) = last.strip_suffix('s') {
        stem.to_string()
    } else {
        last.to_string()
    }
}

fn resource_route_for_method(
    method_name: &str,
    resource: &str,
    param_names: &[Ident],
) -> Option<(Verb, String)> {
    let singular = singularize_resource(resource);
    let placeholder_name = param_names
        .iter()
        .find(|p| *p == &singular)
        .map(Ident::to_string)
        .unwrap_or(singular);
    match method_name {
        "index" => Some((Verb::Get, "/".to_string())),
        "create" => Some((Verb::Get, "/create".to_string())),
        "store" => Some((Verb::Post, "/".to_string())),
        "show" => Some((Verb::Get, format!("/{{{}}}", placeholder_name))),
        "edit" => Some((Verb::Get, format!("/{{{}}}/edit", placeholder_name))),
        "update" => Some((Verb::Put, format!("/{{{}}}", placeholder_name))),
        "destroy" => Some((Verb::Delete, format!("/{{{}}}", placeholder_name))),
        _ => None,
    }
}

fn extract_doc_string(attrs: &[Attribute]) -> Option<String> {
    let mut lines = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("doc") {
            if let syn::Meta::NameValue(nv) = &attr.meta {
                if let Expr::Lit(expr_lit) = &nv.value {
                    if let Lit::Str(lit) = &expr_lit.lit {
                        lines.push(lit.value().trim().to_string());
                    }
                }
            }
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

pub fn expand_controller(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    let args: ControllerArgs = syn::parse2(attr)?;
    let mut item_impl: ItemImpl = syn::parse2(item)?;

    if !item_impl.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item_impl.generics,
            "controller tidak mendukung generic pada impl di v1",
        ));
    }
    if let Some((_, trait_path, _)) = &item_impl.trait_ {
        return Err(syn::Error::new_spanned(
            trait_path,
            "#[controller] hanya berlaku pada inherent impl, bukan trait impl",
        ));
    }

    let self_ty = &item_impl.self_ty;
    let ctrl_ident = match self_ty.as_ref() {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident.clone())
            .ok_or_else(|| syn::Error::new_spanned(self_ty, "nama tipe controller tidak valid"))?,
        _ => {
            return Err(syn::Error::new_spanned(
                self_ty,
                "nama tipe controller tidak valid",
            ));
        }
    };

    let prefix = args.prefix.clone().unwrap_or_else(|| {
        if let Some(ref res) = args.resource {
            format!("/{}", res.trim().trim_matches('/'))
        } else {
            "/".to_string()
        }
    });
    let mode_tokens = match args.mode {
        Some(true) => quote!(::pakem::__private::ResponseMode::Web),
        _ => quote!(::pakem::__private::ResponseMode::Api),
    };
    let ctrl_mw = &args.middleware;

    let mut route_registrations = Vec::new();
    let mut wrapper_fns = Vec::new();
    #[allow(unused_mut)]
    let mut manifest_submissions: Vec<TokenStream2> = Vec::new();
    let mut seen_routes: HashMap<(Verb, String), Ident> = HashMap::new();

    for impl_item in &mut item_impl.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };

        validate_method_signature(method)?;

        let mut route_spec: Option<(Verb, RouteAttrArgs, proc_macro2::Span)> = None;
        let mut permissions: Vec<String> = Vec::new();
        let mut policy_checks: Vec<(String, Ident)> = Vec::new();
        let mut is_public = false;
        let mut kept_attrs: Vec<Attribute> = Vec::new();
        let mut cfg_attrs: Vec<Attribute> = Vec::new();

        for attr in method.attrs.drain(..) {
            if let Some(ident) = attr.path().get_ident() {
                if let Some(verb) = Verb::from_ident(ident) {
                    if route_spec.is_some() {
                        return Err(syn::Error::new_spanned(
                            &attr,
                            "satu metode hanya boleh punya satu atribut route",
                        ));
                    }
                    let parsed: RouteAttrArgs = attr.parse_args()?;
                    route_spec = Some((verb, parsed, attr.span()));
                    continue;
                }
                if ident == "authorize" {
                    let parsed: AuthorizeArgs = attr.parse_args()?;
                    permissions.extend(parsed.perms);
                    continue;
                }
                if ident == "can" {
                    let parsed: CanArgs = attr.parse_args()?;
                    policy_checks.push((parsed.ability, parsed.target));
                    continue;
                }
                if ident == "public" {
                    if !matches!(attr.meta, syn::Meta::Path(_)) {
                        return Err(syn::Error::new_spanned(
                            &attr,
                            "#[public] tidak menerima argumen",
                        ));
                    }
                    is_public = true;
                    continue;
                }
                if ident == "cfg" {
                    cfg_attrs.push(attr.clone());
                }
            }
            kept_attrs.push(attr);
        }

        let doc_str = extract_doc_string(&kept_attrs);
        method.attrs = kept_attrs;

        // Collect parameter names & types
        let mut param_idents = Vec::new();
        let mut param_types = Vec::new();
        for arg in &method.sig.inputs {
            let FnArg::Typed(pat_type) = arg else {
                return Err(syn::Error::new_spanned(
                    arg,
                    "metode controller tidak boleh memakai self; tulis sebagai fungsi asosiasi",
                ));
            };
            let Pat::Ident(pat_ident) = pat_type.pat.as_ref() else {
                return Err(syn::Error::new_spanned(
                    &pat_type.pat,
                    "parameter controller harus berupa nama biasa, bukan pola",
                ));
            };
            param_idents.push(pat_ident.ident.clone());
            param_types.push(pat_type.ty.clone());
        }

        // Resolve route (explicit or via resource convention)
        let (verb, route_args, route_span) = match route_spec {
            Some(spec) => spec,
            None => {
                if let Some(ref res_name) = args.resource {
                    let m_name = method.sig.ident.to_string();
                    let Some((v, p)) = resource_route_for_method(&m_name, res_name, &param_idents)
                    else {
                        return Err(syn::Error::new_spanned(
                            &method.sig.ident,
                            "metode di luar daftar resource harus memiliki atribut route",
                        ));
                    };
                    (
                        v,
                        RouteAttrArgs {
                            path: p,
                            name: None,
                            status: if v == Verb::Post { 201 } else { 200 },
                            middleware: Vec::new(),
                        },
                        method.sig.ident.span(),
                    )
                } else {
                    continue; // helper method without route attribute
                }
            }
        };

        #[cfg(feature = "strict-auth")]
        if matches!(verb, Verb::Post | Verb::Put | Verb::Patch | Verb::Delete)
            && permissions.is_empty()
            && policy_checks.is_empty()
            && !is_public
        {
            return Err(syn::Error::new(
                route_span,
                format!(
                    "strict-auth: metode mutasi `{}::{}` ({} {}) wajib memiliki #[authorize(...)], #[can(...)], atau #[public]",
                    ctrl_ident,
                    method.sig.ident,
                    verb.as_str(),
                    route_args.path
                ),
            ));
        }
        #[cfg(not(feature = "strict-auth"))]
        let _ = is_public;

        // Validate placeholders match parameter names
        let placeholders = extract_path_placeholders(&route_args.path);
        let placeholder_set: HashSet<&str> = placeholders.iter().map(String::as_str).collect();
        let param_name_set: HashSet<String> =
            param_idents.iter().map(ToString::to_string).collect();
        for ph in &placeholders {
            if !param_name_set.contains(ph) {
                return Err(syn::Error::new(
                    route_span,
                    format!(
                        "path {} memuat {{{}}}, tetapi tidak ada parameter bernama {}",
                        route_args.path, ph, ph
                    ),
                ));
            }
        }

        // Duplicate (verb, path) check inside same controller
        let norm_subpath = if route_args.path.is_empty() {
            "/".to_string()
        } else {
            route_args.path.clone()
        };
        if let Some(prev_fn) = seen_routes.insert((verb, norm_subpath.clone()), method.sig.ident.clone())
        {
            return Err(syn::Error::new(
                route_span,
                format!(
                    "rute duplikat {} {} pada metode {} dan {}",
                    verb.as_str(),
                    norm_subpath,
                    prev_fn,
                    method.sig.ident
                ),
            ));
        }

        // Wrap body & normalize return type to Reply
        wrap_method_body(&mut method.block);
        if matches!(method.sig.output, ReturnType::Default) {
            method.sig.output = syn::parse_quote!(-> ::pakem::__private::Reply);
        }

        // Generate Axum wrapper function
        let method_ident = &method.sig.ident;
        let wrapper_ident = format_ident!("__pakem_{}_{}", ctrl_ident, method_ident);
        let action_str = format!("{}@{}", ctrl_ident, method_ident);

        let mut extractions = Vec::new();
        for (p_ident, p_ty) in param_idents.iter().zip(param_types.iter()) {
            let p_name_str = p_ident.to_string();
            if placeholder_set.contains(p_name_str.as_str()) {
                extractions.push(quote! {
                    let #p_ident = <#p_ty as ::pakem::__private::FromRoute>::from_route(
                        #p_name_str,
                        __pakem_ctx.route(#p_name_str)?,
                        &__pakem_ctx,
                    ).await?;
                });
            } else {
                extractions.push(quote! {
                    let #p_ident = <#p_ty as ::pakem::__private::FromContext>::from_context(&__pakem_ctx).await?;
                });
            }
        }

        let auth_check = if permissions.is_empty() {
            quote!()
        } else {
            quote! {
                ::pakem::__private::authorize(&__pakem_ctx, &[#(#permissions),*]).await?;
            }
        };

        let policy_tokens: Vec<TokenStream2> = policy_checks
            .iter()
            .map(|(ability, target)| {
                quote! {
                    ::pakem::__private::authorize_policy(&__pakem_ctx, #ability, &#target).await?;
                }
            })
            .collect();

        let status_code = route_args.status;
        wrapper_fns.push(quote! {
            #(#cfg_attrs)*
            #[allow(non_snake_case)]
            async fn #wrapper_ident(__pakem_ctx: ::pakem::__private::Ctx) -> ::axum::response::Response {
                ::pakem::__private::run_with(__pakem_ctx, #mode_tokens, #status_code, |__pakem_ctx| async move {
                    #auth_check
                    #(#extractions)*
                    #(#policy_tokens)*
                    #self_ty::#method_ident(#(#param_idents),*).await
                }).await
            }
        });

        let verb_tokens = verb.as_variant_tokens();
        let name_tokens = match route_args.name {
            Some(ref n) => quote!(::core::option::Option::Some(#n)),
            None => quote!(::core::option::Option::None),
        };
        let doc_tokens = match doc_str {
            Some(ref d) => quote!(::core::option::Option::Some(#d)),
            None => quote!(::core::option::Option::None),
        };
        let route_mw = &route_args.middleware;

        #[cfg(feature = "manifest")]
        {
            let verb_str = verb.as_str();
            let full_path = join_manifest_route_path(&prefix, &norm_subpath);
            let route_name_str = route_args.name.as_deref().unwrap_or("");
            let auth_str = if !permissions.is_empty() {
                permissions.join(",")
            } else if !policy_checks.is_empty() {
                policy_checks
                    .iter()
                    .map(|(ab, _)| format!("policy:{ab}"))
                    .collect::<Vec<_>>()
                    .join(",")
            } else if is_public {
                "public".to_string()
            } else {
                String::new()
            };

            let req_type_tokens = param_idents
                .iter()
                .zip(param_types.iter())
                .find_map(|(p_ident, p_ty)| {
                    let p_name = p_ident.to_string();
                    if placeholder_set.contains(p_name.as_str()) {
                        return None;
                    }
                    let ty_str = quote!(#p_ty).to_string().replace(' ', "");
                    let short = ty_str.rsplit("::").next().unwrap_or(&ty_str);
                    if matches!(short, "Ctx" | "Request" | "HttpRequest" | "AppState") {
                        return None;
                    }
                    Some(quote!(::core::option::Option::Some(#short)))
                })
                .unwrap_or_else(|| quote!(::core::option::Option::None));

            let mut all_mw: Vec<String> = ctrl_mw.clone();
            all_mw.extend(route_mw.iter().cloned());

            manifest_submissions.push(quote! {
                #(#cfg_attrs)*
                ::pakem::__private::inventory::submit! {
                    ::pakem::__private::ManifestEntry::Route {
                        method: #verb_str,
                        path: #full_path,
                        name: #route_name_str,
                        controller: stringify!(#ctrl_ident),
                        handler: stringify!(#method_ident),
                        auth: #auth_str,
                        middleware: &[#(#all_mw),*],
                        request_type: #req_type_tokens,
                    }
                }
            });
        }

        route_registrations.push(quote! {
            #(#cfg_attrs)*
            let __pakem_routes = __pakem_routes.route(
                #verb_tokens,
                #norm_subpath,
                #wrapper_ident,
                #action_str,
                #name_tokens,
                #status_code,
                &[#(#route_mw),*],
                &[#(#permissions),*],
                #doc_tokens,
            );
        });
    }

    Ok(quote! {
        #item_impl

        impl #self_ty {
            pub fn routes() -> ::pakem::__private::Routes {
                let __pakem_routes = ::pakem::__private::Routes::new(#prefix, stringify!(#ctrl_ident))
                    .mode(#mode_tokens)
                    .middleware(&[#(#ctrl_mw),*]);
                #(#route_registrations)*
                __pakem_routes
            }
        }

        impl ::pakem::__private::PakemController for #self_ty {
            fn routes() -> ::pakem::__private::Routes {
                Self::routes()
            }
        }

        #(#wrapper_fns)*

        ::pakem::__private::inventory::submit! {
            ::pakem::__private::RouteSet::new(stringify!(#ctrl_ident), #self_ty::routes)
        }

        #(#manifest_submissions)*
    })
}

#[cfg(feature = "manifest")]
fn join_manifest_route_path(prefix: &str, sub: &str) -> String {
    let p = prefix.trim().trim_end_matches('/');
    let s = sub.trim();
    if p.is_empty() {
        if s.is_empty() || s == "/" {
            "/".to_string()
        } else if s.starts_with('/') {
            s.to_string()
        } else {
            format!("/{s}")
        }
    } else if s.is_empty() || s == "/" {
        if p.starts_with('/') {
            p.to_string()
        } else {
            format!("/{p}")
        }
    } else {
        let s_clean = s.trim_start_matches('/');
        let p_clean = if p.starts_with('/') {
            p.to_string()
        } else {
            format!("/{p}")
        };
        format!("{p_clean}/{s_clean}")
    }
}

fn validate_method_signature(method: &ImplItemFn) -> Result<()> {
    if !matches!(method.vis, Visibility::Public(_)) {
        return Err(syn::Error::new_spanned(
            &method.sig.ident,
            "metode controller harus pub",
        ));
    }
    if method.sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            &method.sig.ident,
            "metode controller harus async fn",
        ));
    }
    if let Some(FnArg::Receiver(recv)) = method.sig.inputs.first() {
        return Err(syn::Error::new_spanned(
            recv,
            "metode controller tidak boleh memakai self; tulis sebagai fungsi asosiasi",
        ));
    }
    if !is_reply_return_type(&method.sig.output) {
        return Err(syn::Error::new_spanned(
            &method.sig.output,
            "tipe kembalian controller harus Reply (atau dihilangkan)",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::expand_controller;
    use quote::quote;

    fn err_msg(attr: proc_macro2::TokenStream, item: proc_macro2::TokenStream) -> String {
        expand_controller(attr, item)
            .expect_err("seharusnya gagal kontrak macro")
            .to_string()
    }

    #[test]
    fn wp2_contract_error_messages_indonesian() {
        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] async fn index() -> Reply { () } })
        )
        .contains("metode controller harus pub"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] pub fn index() -> Reply { () } })
        )
        .contains("metode controller harus async fn"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] pub async fn index(&self) -> Reply { () } })
        )
        .contains("metode controller tidak boleh memakai self"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] pub async fn index((a, b): (i64, i64)) -> Reply { () } })
        )
        .contains("parameter controller harus berupa nama biasa, bukan pola"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] #[post("/")] pub async fn index() -> Reply { () } })
        )
        .contains("satu metode hanya boleh punya satu atribut route"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/{post}")] pub async fn show() -> Reply { () } })
        )
        .contains("path /{post} memuat {post}, tetapi tidak ada parameter bernama post"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/", status = 999)] pub async fn index() -> Reply { () } })
        )
        .contains("status harus berupa angka HTTP yang valid"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C { #[get("/")] pub async fn index() -> String { "hi".into() } })
        )
        .contains("tipe kembalian controller harus Reply (atau dihilangkan)"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl<T> C<T> { #[get("/")] pub async fn index() -> Reply { () } })
        )
        .contains("controller tidak mendukung generic pada impl di v1"));

        assert!(err_msg(
            quote!("/p"),
            quote!(impl C {
                #[get("/a")] pub async fn a() -> Reply { () }
                #[get("/a")] pub async fn b() -> Reply { () }
            })
        )
        .contains("rute duplikat GET /a"));
    }
}
