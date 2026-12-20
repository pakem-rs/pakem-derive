use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Ident, ItemFn, LitInt, LitStr, Result, Token};

struct ViewComposerArgs {
    pattern: String,
    var_name: Option<String>,
    cache_secs: Option<u64>,
    cache_key: Option<String>,
}

impl Parse for ViewComposerArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let pattern_lit: LitStr = input.parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                "#[view_composer] membutuhkan pola template, misalnya #[view_composer(\"backend.*\")]",
            )
        })?;
        let mut out = Self {
            pattern: pattern_lit.value(),
            var_name: None,
            cache_secs: None,
            cache_key: None,
        };
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "as" || key == "key" || key == "var" {
                let lit: LitStr = input.parse()?;
                out.var_name = Some(lit.value());
            } else if key == "cache_secs" {
                let lit: LitInt = input.parse()?;
                out.cache_secs = Some(lit.base10_parse::<u64>()?);
            } else if key == "cache_key" {
                let lit: LitStr = input.parse()?;
                out.cache_key = Some(lit.value());
            } else {
                return Err(syn::Error::new_spanned(
                    key,
                    "argumen #[view_composer] tidak dikenal; gunakan `as = \"...\"`, `cache_secs = N`, atau `cache_key = \"...\"`",
                ));
            }
        }
        Ok(out)
    }
}

pub fn expand_view_composer(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    let args: ViewComposerArgs = syn::parse2(attr)?;
    let func: ItemFn = syn::parse2(item)?;
    let fn_ident = &func.sig.ident;
    let var_name = args
        .var_name
        .unwrap_or_else(|| fn_ident.to_string());
    let id_str = format!("composer::{}", fn_ident);
    let wrapper_ident = format_ident!("__pakem_view_composer_wrap_{}", fn_ident);
    let pattern = &args.pattern;

    let cache_secs_tokens = match args.cache_secs {
        Some(n) => quote!(::core::option::Option::Some(#n)),
        None => quote!(::core::option::Option::None),
    };
    let cache_key_tokens = match args.cache_key {
        Some(ref k) => quote!(::core::option::Option::Some(#k)),
        None => quote!(::core::option::Option::None),
    };

    #[cfg(feature = "manifest")]
    let manifest_submit = quote! {
        ::pakem::__private::inventory::submit! {
            ::pakem::__private::ManifestEntry::Slot(::pakem::__private::SlotMeta {
                id: #id_str,
                kind: ::pakem::__private::SlotKind::ViewComposer,
                description: #pattern,
                example: "",
                inputs: &[],
            })
        }
    };
    #[cfg(not(feature = "manifest"))]
    let manifest_submit = quote!();

    Ok(quote! {
        #func

        fn #wrapper_ident(__ctx: &::pakem::__private::Ctx) -> ::pakem::__private::ComposerFut<'_> {
            ::std::boxed::Box::pin(async move {
                let val = #fn_ident(__ctx).await?;
                ::core::result::Result::Ok(::pakem::__private::serde_json::to_value(val).map_err(|e| {
                    ::pakem::__private::AppError::Generic(format!("Gagal serialisasi view_composer: {}", e))
                })?)
            })
        }

        ::pakem::__private::inventory::submit! {
            ::pakem::__private::ViewComposerEntry {
                id: #id_str,
                pattern: #pattern,
                var_name: #var_name,
                cache_secs: #cache_secs_tokens,
                cache_key: #cache_key_tokens,
                handler: #wrapper_ident,
            }
        }

        #manifest_submit
    })
}
