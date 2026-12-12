use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, ItemStruct, LitStr, Result, Token, Type};

struct FilterArgs {
    model: Type,
}

impl Parse for FilterArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let key: Ident = input.parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                "#[filter] membutuhkan `model = NamaModel`, misalnya #[filter(model = Post)]",
            )
        })?;
        if key != "model" {
            return Err(syn::Error::new_spanned(
                key,
                "argumen #[filter] harus `model = NamaModel`",
            ));
        }
        input.parse::<Token![=]>()?;
        let model: Type = input.parse()?;
        Ok(Self { model })
    }
}

struct StrListArgs {
    items: Vec<String>,
}

impl Parse for StrListArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut items = Vec::new();
        while !input.is_empty() {
            let lit: LitStr = input.parse()?;
            items.push(lit.value());
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else {
                break;
            }
        }
        Ok(Self { items })
    }
}

struct SortAttrArgs {
    allow: Vec<String>,
    default: Option<String>,
}

impl Parse for SortAttrArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut allow = Vec::new();
        let mut default = None;
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let lit: LitStr = input.parse()?;
            if key == "allow" {
                allow = lit
                    .value()
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            } else if key == "default" {
                default = Some(lit.value());
            } else {
                return Err(syn::Error::new_spanned(
                    key,
                    "argumen #[sort] tidak dikenal; gunakan `allow = \"...\"` dan `default = \"...\"`",
                ));
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else {
                break;
            }
        }
        if allow.is_empty() {
            return Err(syn::Error::new(
                input.span(),
                "#[sort] wajib menentukan `allow = \"kolom1,kolom2\"`",
            ));
        }
        if let Some(ref def) = default {
            let def_col = def.trim().strip_prefix('-').unwrap_or(def.trim());
            if !allow.iter().any(|a| a == def_col) {
                return Err(syn::Error::new(
                    input.span(),
                    format!("kolom default '{}' harus terdaftar di `allow`", def_col),
                ));
            }
        }
        Ok(Self { allow, default })
    }
}

pub fn expand_filter(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    let args: FilterArgs = syn::parse2(attr)?;
    let mut input_struct: ItemStruct = syn::parse2(item)?;

    if !input_struct.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input_struct.generics,
            "#[filter] belum mendukung generic parameters",
        ));
    }

    let model_ty = &args.model;
    let name = &input_struct.ident;

    let mut apply_stmts = Vec::new();
    let mut between_parsers = Vec::new();
    let mut page_expr: Option<TokenStream2> = None;

    for f in &mut input_struct.fields {
        let Some(ref f_ident) = f.ident else {
            continue;
        };
        let f_name = f_ident.to_string();
        let mut kept_attrs = Vec::new();

        for a in f.attrs.drain(..) {
            let Some(ident) = a.path().get_ident() else {
                kept_attrs.push(a);
                continue;
            };
            if ident == "eq" {
                let col = if a.meta.require_path_only().is_ok() {
                    f_name.clone()
                } else {
                    let parsed: StrListArgs = a.parse_args()?;
                    parsed
                        .items
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| f_name.clone())
                };
                crate::validate_sql_ident(&col, a.path().get_ident().unwrap().span(), "kolom")?;
                apply_stmts.push(quote! {
                    if let ::core::option::Option::Some(ref v) = self.#f_ident {
                        qb = qb.where_eq(#col, v.to_string());
                    }
                });
            } else if ident == "search" {
                let parsed: StrListArgs = a.parse_args()?;
                if parsed.items.is_empty() {
                    return Err(syn::Error::new_spanned(
                        &a,
                        "#[search] membutuhkan minimal satu nama kolom",
                    ));
                }
                for col in &parsed.items {
                    crate::validate_sql_ident(col, a.path().get_ident().unwrap().span(), "kolom")?;
                }
                let cols = &parsed.items;
                apply_stmts.push(quote! {
                    if let ::core::option::Option::Some(ref term) = self.#f_ident {
                        let trimmed = term.trim();
                        if !trimmed.is_empty() {
                            qb = qb.search(&[#(#cols),*], trimmed);
                        }
                    }
                });
            } else if ident == "between" {
                let parsed: StrListArgs = a.parse_args()?;
                let col = parsed
                    .items
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| f_name.clone());
                crate::validate_sql_ident(&col, a.path().get_ident().unwrap().span(), "kolom")?;
                between_parsers.push(quote! {
                    if let ::core::option::Option::Some(range) = ::pakem::__private::DateRange::from_query_with_prefix(__q, #f_name) {
                        parsed.#f_ident = ::core::option::Option::Some(range);
                    }
                });
                apply_stmts.push(quote! {
                    if let ::core::option::Option::Some(ref range) = self.#f_ident {
                        if let ::core::option::Option::Some(ref from_val) = range.from {
                            qb = qb.where_gte(#col, from_val.as_str());
                        }
                        if let ::core::option::Option::Some(ref to_val) = range.to {
                            qb = qb.where_lte(#col, to_val.as_str());
                        }
                    }
                });
            } else if ident == "sort" {
                let parsed: SortAttrArgs = a.parse_args()?;
                let allow = &parsed.allow;
                let def_tok = match parsed.default {
                    Some(ref d) => quote!(::core::option::Option::Some(#d)),
                    None => quote!(::core::option::Option::None),
                };
                apply_stmts.push(quote! {
                    qb = ::pakem::__private::apply_sort_whitelisted(
                        qb,
                        self.#f_ident.as_deref(),
                        &[#(#allow),*],
                        #def_tok,
                    )?;
                });
            } else if ident == "page" {
                page_expr = Some(quote!(self.#f_ident));
                kept_attrs.push(syn::parse_quote!(#[serde(skip)]));
            } else {
                kept_attrs.push(a);
            }
        }
        f.attrs = kept_attrs;
    }

    let page_init = if page_expr.is_some() {
        //Cari nama field bertipe Page
        let mut set_page = quote!();
        for f in &input_struct.fields {
            if let Some(ref f_ident) = f.ident {
                if let Type::Path(tp) = &f.ty {
                    if tp.path.segments.last().is_some_and(|s| s.ident == "Page") {
                        set_page = quote! {
                            parsed.#f_ident = ::pakem::__private::Page::from_query_str(__q);
                        };
                        break;
                    }
                }
            }
        }
        set_page
    } else {
        quote!()
    };

    let page_method = match page_expr {
        Some(expr) => quote! {
            fn page(&self) -> ::pakem::__private::Page {
                #expr
            }
        },
        None => quote!(),
    };

    Ok(quote! {
        #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
        #input_struct

        #[automatically_derived]
        impl ::pakem::__private::FromContext for #name {
            async fn from_context(ctx: &::pakem::__private::Ctx) -> ::core::result::Result<Self, ::pakem::__private::AppError> {
                let __q = ctx.query_raw();
                let mut parsed: Self = ::pakem::serde_urlencoded::from_str(__q).unwrap_or_default();
                #(#between_parsers)*
                #page_init
                ::core::result::Result::Ok(parsed)
            }
        }

        #[automatically_derived]
        impl ::pakem::__private::Applies<#model_ty> for #name {
            fn apply_to<'a>(
                &self,
                mut qb: ::pakem::prelude::QueryBuilder<'a, #model_ty>,
            ) -> ::core::result::Result<::pakem::prelude::QueryBuilder<'a, #model_ty>, ::pakem::__private::AppError> {
                #(#apply_stmts)*
                ::core::result::Result::Ok(qb)
            }

            #page_method
        }
    })
}
