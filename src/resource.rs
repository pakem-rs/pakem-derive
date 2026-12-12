use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, LitStr, Result, Type};

pub fn expand_resource(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "#[derive(Resource)] belum mendukung generic parameters",
        ));
    }

    let mut from_model: Option<Type> = None;
    for attr in &input.attrs {
        if attr.path().is_ident("resource") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("from") {
                    let val = meta.value()?;
                    let ty: Type = val.parse()?;
                    from_model = Some(ty);
                    Ok(())
                } else {
                    Err(meta.error("atribut #[resource(...)] pada struct hanya mendukung `from = NamaModel`"))
                }
            })?;
        }
    }

    let fields = match &input.data {
        syn::Data::Struct(s) => match &s.fields {
            syn::Fields::Named(named) => &named.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input.ident,
                    "#[derive(Resource)] hanya mendukung struct dengan named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "#[derive(Resource)] hanya dapat digunakan pada struct",
            ));
        }
    };

    let mut field_serializers = Vec::new();
    let mut from_assignments = Vec::new();

    for f in fields {
        let Some(ref f_ident) = f.ident else {
            continue;
        };
        let mut json_key = f_ident.to_string();
        let mut skip_if_none = false;

        for attr in &f.attrs {
            if attr.path().is_ident("resource") {
                attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("rename") {
                        let val = meta.value()?;
                        let s: LitStr = val.parse()?;
                        json_key = s.value();
                        Ok(())
                    } else if meta.path.is_ident("skip_if_none") {
                        skip_if_none = true;
                        Ok(())
                    } else {
                        Err(meta.error("atribut #[resource(...)] pada field hanya mendukung `rename = \"...\"` atau `skip_if_none`"))
                    }
                })?;
            }
        }

        if skip_if_none {
            field_serializers.push(quote! {
                let __val = ::pakem::serde_json::to_value(&self.#f_ident)
                    .unwrap_or(::pakem::serde_json::Value::Null);
                if !__val.is_null() {
                    __map.insert(::std::string::String::from(#json_key), __val);
                }
            });
        } else {
            field_serializers.push(quote! {
                let __val = ::pakem::serde_json::to_value(&self.#f_ident)
                    .unwrap_or(::pakem::serde_json::Value::Null);
                __map.insert(::std::string::String::from(#json_key), __val);
            });
        }

        from_assignments.push(quote! {
            #f_ident: src.#f_ident
        });
    }

    let from_impl = match from_model {
        Some(ref model_ty) => quote! {
            #[automatically_derived]
            impl ::core::convert::From<#model_ty> for #name {
                fn from(src: #model_ty) -> Self {
                    Self {
                        #(#from_assignments),*
                    }
                }
            }
        },
        None => quote!(),
    };

    Ok(quote! {
        #[automatically_derived]
        impl ::pakem::__private::JsonResourceValue for #name {
            fn to_resource_json(&self) -> ::pakem::serde_json::Value {
                let mut __map = ::pakem::serde_json::Map::new();
                #(#field_serializers)*
                ::pakem::serde_json::Value::Object(__map)
            }
        }

        #[automatically_derived]
        impl ::pakem::__private::IntoReply for #name {
            fn into_reply(self) -> ::pakem::__private::Reply {
                ::pakem::__private::reply_data(
                    <Self as ::pakem::__private::JsonResourceValue>::to_resource_json(&self)
                )
            }
        }

        #from_impl
    })
}
