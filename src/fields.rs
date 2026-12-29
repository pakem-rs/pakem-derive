use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields};

/// Menghasilkan `{Name}Fields` berisi konstanta `pakem::support::Field<Name, FieldTy>`.
/// Generates `{Name}Fields` holding zero-cost `pakem::support::Field<Name, FieldTy>` constants.
pub fn expand_pakem_fields(input: DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`#[derive(PakemFields)]` v0.1 belum mendukung struct generik / generic structs are not yet supported",
        ));
    }

    let struct_ident = &input.ident;
    let struct_vis = &input.vis;
    let fields_ident = format_ident!("{}Fields", struct_ident);

    let named_fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => &named.named,
            _ => {
                return Err(syn::Error::new_spanned(
                    struct_ident,
                    "`#[derive(PakemFields)]` hanya mendukung struct dengan named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                struct_ident,
                "`#[derive(PakemFields)]` hanya mendukung struct",
            ));
        }
    };

    let mut consts = Vec::with_capacity(named_fields.len());
    for field in named_fields {
        let Some(field_ident) = &field.ident else {
            continue;
        };
        let field_vis = &field.vis;
        let field_ty = &field.ty;

        consts.push(quote! {
            #[allow(non_upper_case_globals)]
            #field_vis const #field_ident: ::pakem::support::Field<#struct_ident, #field_ty> = {
                #[inline]
                fn __get(x: &#struct_ident) -> &#field_ty {
                    &x.#field_ident
                }
                ::pakem::support::Field::new(__get)
            };
        });
    }

    let doc = format!(
        "Penunjuk field zero-cost untuk `{struct_ident}` (dibuat oleh `#[derive(PakemFields)]`)."
    );

    Ok(quote! {
        #[doc = #doc]
        #struct_vis struct #fields_ident;

        impl #fields_ident {
            #(#consts)*
        }
    })
}
