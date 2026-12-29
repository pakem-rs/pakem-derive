use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Attribute, ItemStruct, LitStr, Result};

mod controller;
mod fields;
mod filter;
mod middleware_provider;
mod request;
mod resource;
mod service;
mod view_composer;

/// Attribute macro untuk mendaftarkan view composer dengan glob terkompilasi, memoization per-request,
/// serta cache TTL opsional.
#[proc_macro_attribute]
pub fn view_composer(attr: TokenStream, item: TokenStream) -> TokenStream {
    match view_composer::expand_view_composer(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk fungsi middleware bersih (`pub async fn nama(ctx: Ctx) -> Next`).
#[proc_macro_attribute]
pub fn middleware(attr: TokenStream, item: TokenStream) -> TokenStream {
    match middleware_provider::expand_middleware(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk provider aplikasi (`register` & `boot`).
#[proc_macro_attribute]
pub fn provider(attr: TokenStream, item: TokenStream) -> TokenStream {
    match middleware_provider::expand_provider(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk service stateless (`#[service]`).
#[proc_macro_attribute]
pub fn service(attr: TokenStream, item: TokenStream) -> TokenStream {
    match service::expand_service(attr.into(), item.into(), "service") {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk repository stateless (`#[repository]`).
#[proc_macro_attribute]
pub fn repository(attr: TokenStream, item: TokenStream) -> TokenStream {
    match service::expand_service(attr.into(), item.into(), "repository") {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk membungkus fungsi async dalam transaksi ACID ambient (`#[transactional]`).
#[proc_macro_attribute]
pub fn transactional(attr: TokenStream, item: TokenStream) -> TokenStream {
    match service::expand_transactional_standalone(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Attribute macro untuk mencatat jejak audit setelah fungsi async berhasil (`#[audit("...")]`).
#[proc_macro_attribute]
pub fn audit(attr: TokenStream, item: TokenStream) -> TokenStream {
    match service::expand_audit_standalone(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}
#[proc_macro_attribute]
pub fn filter(attr: TokenStream, item: TokenStream) -> TokenStream {
    match filter::expand_filter(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Derive macro untuk membentuk JSON resource (`IntoReply` + opsional `From<Model>`).
#[proc_macro_derive(Resource, attributes(resource))]
pub fn resource_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syn::DeriveInput);
    match resource::expand_resource(&input) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Derive macro untuk menghasilkan struct pendamping `{Name}Fields` berisi konstanta
/// `pakem::support::Field<Name, FieldTy>` untuk chaining koleksi tanpa closure.
#[proc_macro_derive(PakemFields)]
pub fn derive_pakem_fields(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syn::DeriveInput);
    fields::expand_pakem_fields(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
#[proc_macro_attribute]
pub fn request(attr: TokenStream, item: TokenStream) -> TokenStream {
    match request::expand_request(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

#[proc_macro_attribute]
pub fn rules(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let ts = proc_macro2::TokenStream::from(item);
    syn::Error::new_spanned(
        ts,
        "atribut rules hanya berlaku pada field di dalam struct yang diberi #[request]",
    )
    .into_compile_error()
    .into()
}

#[proc_macro_attribute]
pub fn label(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let ts = proc_macro2::TokenStream::from(item);
    syn::Error::new_spanned(
        ts,
        "atribut label hanya berlaku pada field di dalam struct yang diberi #[request]",
    )
    .into_compile_error()
    .into()
}

/// Attribute macro untuk mengubah `impl MyController` menjadi handler Axum, `routes()`,
/// dan penemuan otomatis berbasis `inventory`.
///
/// Batas tanggung jawab otorisasi (*Single Source of Truth*):
/// - `#[controller]` + `#[authorize("perm.key")]`: menegakkan RBAC level route.
/// - `#[request]` + `#[authorize]`: dicadangkan untuk pemeriksaan policy kepemilikan/resource.
/// - `#[public]`: menandai endpoint mutasi (`POST`/`PUT`/`PATCH`/`DELETE`) sengaja terbuka
///   saat feature `strict-auth` diaktifkan.
#[proc_macro_attribute]
pub fn controller(attr: TokenStream, item: TokenStream) -> TokenStream {
    match controller::expand_controller(attr.into(), item.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

macro_rules! route_attr_outside_controller {
    ($($name:ident),* $(,)?) => {
        $(
            #[proc_macro_attribute]
            pub fn $name(_attr: TokenStream, item: TokenStream) -> TokenStream {
                let ts = proc_macro2::TokenStream::from(item);
                syn::Error::new_spanned(
                    ts,
                    concat!("atribut ", stringify!($name), " hanya berlaku di dalam impl yang diberi #[controller]"),
                )
                .into_compile_error()
                .into()
            }
        )*
    };
}

/// Attribute macro untuk menandai handler mutasi (`#[post]`, `#[put]`, `#[patch]`, `#[delete]`)
/// di dalam `#[controller]` sebagai endpoint publik saat `strict-auth` aktif.
///
/// ```compile_fail
/// // Saat `strict-auth` aktif, `#[post]` tanpa `#[authorize]`, `#[can]`, atau `#[public]` gagal dikompilasi.
/// use pakem_derive::{controller, post};
/// struct UnsafeCtrl;
/// #[controller("/unsafe")]
/// impl UnsafeCtrl {
///     #[post("/")]
///     pub async fn create() {}
/// }
/// ```
#[proc_macro_attribute]
pub fn public(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let ts = proc_macro2::TokenStream::from(item);
    syn::Error::new_spanned(
        ts,
        "atribut public hanya berlaku di dalam impl yang diberi #[controller]",
    )
    .into_compile_error()
    .into()
}

route_attr_outside_controller!(get, post, put, patch, delete, authorize, can);

/// Attribute macro untuk mendeklarasikan Validasi Form dengan gaya yang lebih manusiawi.
/// Contoh:
/// ```rust,ignore
/// #[pakem_form]
/// pub struct RegisterForm {
///     #[rule("required|min:3")]
///     pub name: String,
/// }
/// ```
#[proc_macro_attribute]
pub fn pakem_form(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        let ts = proc_macro2::TokenStream::from(attr);
        return syn::Error::new_spanned(ts, "#[pakem_form] tidak menerima argumen")
            .into_compile_error()
            .into();
    }
    let input_struct = parse_macro_input!(item as ItemStruct);
    match expand_pakem_form(input_struct) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

fn expand_pakem_form(mut input_struct: ItemStruct) -> Result<proc_macro2::TokenStream> {
    for field in input_struct.fields.iter_mut() {
        let mut new_attrs = Vec::new();
        let mut validate_tokens = Vec::new();

        for attr in field.attrs.drain(..) {
            if attr.path().is_ident("rule") {
                let lit_str = attr.parse_args::<LitStr>()?;
                let rule_str = lit_str.value();
                let rules: Vec<&str> = rule_str.split('|').collect();

                let mut min_val: Option<u64> = None;
                let mut max_val: Option<u64> = None;
                let mut length_msg = String::from("Format panjang karakter tidak sesuai");

                for rule in rules {
                    let rule = rule.trim();
                    if rule == "required" {
                        if min_val.is_none() {
                            min_val = Some(1);
                            length_msg = "Field ini wajib diisi".to_string();
                        }
                    } else if rule == "email" {
                        validate_tokens
                            .push(quote! { email(message = "Format email tidak valid") });
                    } else if rule == "url" {
                        validate_tokens
                            .push(quote! { url(message = "Format URL tidak valid") });
                    } else if let Some(val) = rule.strip_prefix("min:") {
                        let num = val.parse::<u64>().map_err(|_| {
                            syn::Error::new(
                                lit_str.span(),
                                format!("Aturan min harus berupa angka positif: '{}'", rule),
                            )
                        })?;
                        min_val = Some(num);
                        length_msg = format!("Minimal {} karakter", num);
                    } else if let Some(val) = rule.strip_prefix("max:") {
                        let num = val.parse::<u64>().map_err(|_| {
                            syn::Error::new(
                                lit_str.span(),
                                format!("Aturan max harus berupa angka positif: '{}'", rule),
                            )
                        })?;
                        max_val = Some(num);
                        if length_msg == "Field ini wajib diisi"
                            || length_msg == "Format panjang karakter tidak sesuai"
                        {
                            length_msg = format!("Maksimal {} karakter", num);
                        }
                    } else if !rule.is_empty() {
                        return Err(syn::Error::new(
                            lit_str.span(),
                            format!(
                                "Aturan #[rule] tidak dikenal: '{}'. Gunakan: required, email, url, min:<n>, max:<n>",
                                rule
                            ),
                        ));
                    }
                }

                if min_val.is_some() || max_val.is_some() {
                    let mut length_args = Vec::new();
                    if let Some(min) = min_val {
                        length_args.push(quote! { min = #min });
                    }
                    if let Some(max) = max_val {
                        length_args.push(quote! { max = #max });
                    }
                    length_args.push(quote! { message = #length_msg });

                    validate_tokens.push(quote! { length(#(#length_args),*) });
                }
            } else {
                new_attrs.push(attr);
            }
        }

        field.attrs = new_attrs;

        if !validate_tokens.is_empty() {
            let validate_attr: Attribute = syn::parse_quote! {
                #[validate(#(#validate_tokens),*)]
            };
            field.attrs.push(validate_attr);
        }
    }

    let name = &input_struct.ident;
    let vis = &input_struct.vis;
    let fields = &input_struct.fields;

    Ok(quote! {
        #[derive(serde::Deserialize, serde::Serialize, validator::Validate)]
        #vis struct #name #fields
    })
}

/// Derive macro untuk mengimplementasikan trait Model secara otomatis di Pakem Framework.
#[proc_macro_derive(PakemModel, attributes(table, primary_key, column, pakem, soft_deletes))]
pub fn pakem_model_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syn::DeriveInput);
    match expand_pakem_model(&input) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

fn validate_sql_ident(name: &str, span: proc_macro2::Span, kind: &str) -> Result<()> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || name.bytes().next().is_some_and(|b| b.is_ascii_digit())
    {
        return Err(syn::Error::new(
            span,
            format!(
                "nama {} '{}' tidak valid: hanya boleh huruf ASCII, angka, dan underscore (tidak diawali angka)",
                kind, name
            ),
        ));
    }
    Ok(())
}

fn to_snake_plural(ident: &str) -> String {
    let mut out = String::with_capacity(ident.len() + 4);
    for (i, ch) in ident.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(ch);
        }
    }
    if out.ends_with('s') {
        out
    } else if out.ends_with('y')
        && out.len() >= 2
        && !matches!(
            out.as_bytes()[out.len() - 2],
            b'a' | b'e' | b'i' | b'o' | b'u'
        )
    {
        out.pop();
        out.push_str("ies");
        out
    } else if out.ends_with("ch") || out.ends_with("sh") || out.ends_with('x') || out.ends_with('z') {
        out.push_str("es");
        out
    } else {
        out.push('s');
        out
    }
}

fn quote_pg(ident: &str) -> String {
    format!("\"{}\"", ident)
}

fn quote_mysql(ident: &str) -> String {
    format!("`{}`", ident)
}

fn quote_mssql(ident: &str) -> String {
    format!("[{}]", ident)
}

/// Deteksi apakah `syn::Type` adalah tipe integer atau `bool` (termasuk di dalam `Option<T>`)
/// menggunakan AST `syn::Type` tanpa melakukan stringification.
#[allow(dead_code)]
fn is_int_or_bool_type(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Path(tp) => {
            let Some(seg) = tp.path.segments.last() else {
                return false;
            };
            let ident_str = seg.ident.to_string();
            if matches!(
                ident_str.as_str(),
                "i64" | "i32" | "i16" | "i8" | "isize" | "u64" | "u32" | "u16" | "u8" | "usize" | "bool"
            ) {
                return true;
            }
            if ident_str == "Option" {
                if let syn::PathArguments::AngleBracketed(ref args) = seg.arguments {
                    for arg in &args.args {
                        if let syn::GenericArgument::Type(inner) = arg {
                            return is_int_or_bool_type(inner);
                        }
                    }
                }
            }
            false
        }
        _ => false,
    }
}

fn expand_pakem_model(input: &syn::DeriveInput) -> Result<proc_macro2::TokenStream> {
    let name = &input.ident;

    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "PakemModel belum mendukung struct dengan generic parameters",
        ));
    }

    // Ambil nama-nama field untuk query SELECT dan INSERT
    let fields = match &input.data {
        syn::Data::Struct(s) => match &s.fields {
            syn::Fields::Named(fields) => fields.named.iter().collect::<Vec<_>>(),
            _ => {
                return Err(syn::Error::new_spanned(
                    &input.ident,
                    "PakemModel hanya bisa digunakan pada struct dengan named fields",
                ));
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "PakemModel hanya bisa digunakan pada struct",
            ));
        }
    };

    // Ambil nama tabel dari atribut #[table("...")] atau #[pakem(table = "...", naming = "...", crate = "...")]
    let mut explicit_table: Option<String> = None;
    let mut explicit_route_key: Option<String> = None;
    let mut snake_plural_naming = false;
    let mut krate: syn::Path = syn::parse_quote!(::pakem);

    for attr in &input.attrs {
        if attr.path().is_ident("table") {
            let lit = attr.parse_args::<LitStr>()?;
            let val = lit.value();
            validate_sql_ident(&val, lit.span(), "tabel")?;
            explicit_table = Some(val);
        } else if attr.path().is_ident("pakem") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("table") {
                    let value = meta.value()?;
                    let s: LitStr = value.parse()?;
                    let val = s.value();
                    validate_sql_ident(&val, s.span(), "tabel")?;
                    explicit_table = Some(val);
                    Ok(())
                } else if meta.path.is_ident("naming") {
                    let value = meta.value()?;
                    let s: LitStr = value.parse()?;
                    match s.value().as_str() {
                        "snake_plural" => snake_plural_naming = true,
                        "legacy" => snake_plural_naming = false,
                        other => {
                            return Err(syn::Error::new(
                                s.span(),
                                format!(
                                    "naming '{}' tidak dikenal; gunakan \"snake_plural\" atau \"legacy\"",
                                    other
                                ),
                            ));
                        }
                    }
                    Ok(())
                } else if meta.path.is_ident("crate") {
                    let value = meta.value()?;
                    let s: LitStr = value.parse()?;
                    krate = s.parse::<syn::Path>()?;
                    Ok(())
                } else if meta.path.is_ident("route_key") {
                    let value = meta.value()?;
                    let s: LitStr = value.parse()?;
                    let val = s.value();
                    validate_sql_ident(&val, s.span(), "route_key")?;
                    explicit_route_key = Some(val);
                    Ok(())
                } else {
                    Err(meta.error(
                        "atribut #[pakem(...)] tidak dikenal; gunakan: table = \"...\", naming = \"snake_plural\", route_key = \"...\", atau crate = \"...\"",
                    ))
                }
            })?;
        }
    }

    let table_name = explicit_table.unwrap_or_else(|| {
        if snake_plural_naming {
            to_snake_plural(&name.to_string())
        } else {
            format!("{}s", name.to_string().to_lowercase())
        }
    });

    // Cari nama field primary key (default "id" jika tidak ada atribut #[primary_key])
    let primary_key_field = fields
        .iter()
        .find(|f| f.attrs.iter().any(|attr| attr.path().is_ident("primary_key")))
        .and_then(|f| {
            f.ident.as_ref().map(|i| {
                let s = i.to_string();
                s.strip_prefix("r#").unwrap_or(&s).to_string()
            })
        })
        .unwrap_or_else(|| "id".to_string());

    let primary_key_ident = fields
        .iter()
        .find(|f| f.attrs.iter().any(|attr| attr.path().is_ident("primary_key")))
        .and_then(|f| f.ident.clone())
        .unwrap_or_else(|| syn::Ident::new("id", proc_macro2::Span::call_site()));

    let mut field_metas: Vec<(String, syn::Ident, syn::Type, bool)> = Vec::with_capacity(fields.len());
    for f in &fields {
        let ident = f.ident.as_ref().unwrap().clone();
        let ty = f.ty.clone();
        let mut is_lazy = f.attrs.iter().any(|attr| attr.path().is_ident("lazy"));
        for attr in &f.attrs {
            if attr.path().is_ident("pakem") {
                attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("lazy") {
                        is_lazy = true;
                        Ok(())
                    } else {
                        Err(meta.error("atribut field #[pakem(...)] tidak dikenal; gunakan: lazy"))
                    }
                })?;
            }
        }
        let col_name = if let Some(attr) = f.attrs.iter().find(|attr| attr.path().is_ident("column")) {
            let lit = attr.parse_args::<LitStr>()?;
            let val = lit.value();
            validate_sql_ident(&val, lit.span(), "kolom")?;
            val
        } else {
            let s = ident.to_string();
            s.strip_prefix("r#").unwrap_or(&s).to_string()
        };
        field_metas.push((col_name, ident, ty, is_lazy));
    }

    let field_names: Vec<String> = field_metas.iter().map(|(c, _, _, _)| c.clone()).collect();
    let eager_field_names: Vec<String> = field_metas
        .iter()
        .filter(|(_, _, _, lazy)| !*lazy)
        .map(|(c, _, _, _)| c.clone())
        .collect();
    let lazy_field_names: Vec<String> = field_metas
        .iter()
        .filter(|(_, _, _, lazy)| *lazy)
        .map(|(c, _, _, _)| c.clone())
        .collect();

    // Field names untuk SELECT SQLite (CAST timestamp ke TEXT agar selalu cocok dengan Option<String>)
    let select_fields = eager_field_names
        .iter()
        .map(|n| {
            let q = quote_pg(n);
            if n == "created_at" || n == "updated_at" || n == "deleted_at" {
                format!("CAST({} AS TEXT) as {}", q, q)
            } else {
                q
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    let mssql_select_fields = eager_field_names
        .iter()
        .map(|n| {
            let q = quote_mssql(n);
            if n == "created_at" || n == "updated_at" || n == "deleted_at" {
                format!("CAST({} AS VARCHAR(64)) as {}", q, q)
            } else {
                q
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    // Field names untuk SELECT MySQL (tanpa heuristik nama kolom / NULL as information — M1)
    let mysql_select_fields = eager_field_names
        .iter()
        .map(|n| {
            let q = quote_mysql(n);
            if n == "created_at" || n == "updated_at" || n == "deleted_at" {
                format!("CAST({} AS CHAR) as {}", q, q)
            } else {
                q
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    // Field names untuk SELECT PostgreSQL (format timestamp dengan to_char agar aman didecode ke Option<String>)
    let pg_select_fields = eager_field_names
        .iter()
        .map(|n| {
            let q = quote_pg(n);
            if n == "created_at" || n == "updated_at" || n == "deleted_at" {
                format!("to_char({}, 'YYYY-MM-DD HH24:MI:SS') as {}", q, q)
            } else {
                q
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    // Field names untuk INSERT (lewati primary key & timestamp auto)
    let insert_metas: Vec<&(String, syn::Ident, syn::Type, bool)> = field_metas
        .iter()
        .filter(|(col, _, _, _)| col != &primary_key_field && col != "created_at" && col != "updated_at" && col != "deleted_at")
        .collect();

    let insert_fields: Vec<String> = insert_metas.iter().map(|(col, _, _, _)| col.clone()).collect();

    let insert_placeholders_q = vec!["?"; insert_fields.len()].join(", ");
    let insert_placeholders_pg = (1..=insert_fields.len())
        .map(|i| format!("${}", i))
        .collect::<Vec<_>>()
        .join(", ");
    let insert_placeholders_mssql = (1..=insert_fields.len())
        .map(|i| format!("@p{}", i))
        .collect::<Vec<_>>()
        .join(", ");

    let insert_sql_fields_pg = insert_fields.iter().map(|c| quote_pg(c)).collect::<Vec<_>>().join(", ");
    let insert_sql_fields_mysql = insert_fields.iter().map(|c| quote_mysql(c)).collect::<Vec<_>>().join(", ");
    let insert_sql_fields_mssql = insert_fields.iter().map(|c| quote_mssql(c)).collect::<Vec<_>>().join(", ");

    let update_set_q = insert_fields
        .iter()
        .map(|n| format!("{} = ?", quote_pg(n)))
        .collect::<Vec<_>>()
        .join(", ");
    let update_set_mysql = insert_fields
        .iter()
        .map(|n| format!("{} = ?", quote_mysql(n)))
        .collect::<Vec<_>>()
        .join(", ");
    let update_set_pg = insert_fields
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{} = ${}", quote_pg(n), i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let update_set_mssql = insert_fields
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{} = @p{}", quote_mssql(n), i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let update_pk_pg_idx = insert_fields.len() + 1;

    let insert_field_refs: Vec<_> = insert_metas.iter().map(|(_, ident, _, _)| {
        quote! { &self.#ident as &dyn #krate::database::row_decoder::ToModelBind }
    }).collect();
    let update_field_refs = &insert_field_refs;

    // Bindings untuk INSERT & UPDATE (jalur fallback Any / MSSQL)
    let insert_bindings_pg: Vec<_> = insert_metas.iter().map(|(_, ident, _, _)| {
        quote! { .bind(&self.#ident) }
    }).collect();

    let insert_bindings_other = insert_bindings_pg.clone();

    let update_bindings: Vec<_> = insert_metas.iter().map(|(_, ident, _, _)| {
        quote! { .bind(&self.#ident) }
    }).collect();

    let has_deleted_at = field_names.iter().any(|n| n == "deleted_at")
        || input.attrs.iter().any(|a| a.path().is_ident("soft_deletes"));
    let has_updated_at = field_names.iter().any(|n| n == "updated_at");

    let tbl_pg = quote_pg(&table_name);
    let tbl_mysql = quote_mysql(&table_name);
    let tbl_mssql = quote_mssql(&table_name);
    let pk_pg = quote_pg(&primary_key_field);
    let pk_mysql = quote_mysql(&primary_key_field);
    let pk_mssql = quote_mssql(&primary_key_field);

    let soft_find_pg = if has_deleted_at { " AND \"deleted_at\" IS NULL" } else { "" };
    let soft_find_mysql = if has_deleted_at { " AND `deleted_at` IS NULL" } else { "" };
    let soft_find_mssql = if has_deleted_at { " AND [deleted_at] IS NULL" } else { "" };
    let soft_all_pg = if has_deleted_at { " WHERE \"deleted_at\" IS NULL" } else { "" };
    let soft_all_mysql = if has_deleted_at { " WHERE `deleted_at` IS NULL" } else { "" };

    // ── Compile-time SQL constants (zero runtime format! / prepare_sql) ───────
    let sql_find_pg = format!(
        "SELECT {} FROM {} WHERE {} = $1{}",
        pg_select_fields, tbl_pg, pk_pg, soft_find_pg
    );
    let sql_find_mysql = format!(
        "SELECT {} FROM {} WHERE {} = ?{}",
        mysql_select_fields, tbl_mysql, pk_mysql, soft_find_mysql
    );
    let sql_find_sqlite = format!(
        "SELECT {} FROM {} WHERE {} = ?{}",
        select_fields, tbl_pg, pk_pg, soft_find_pg
    );
    let sql_find_mssql = format!(
        "SELECT {} FROM {} WHERE {} = @p1{}",
        mssql_select_fields, tbl_mssql, pk_mssql, soft_find_mssql
    );

    let sql_all_pg = format!(
        "SELECT {} FROM {}{} ORDER BY {} DESC",
        pg_select_fields, tbl_pg, soft_all_pg, pk_pg
    );
    let sql_all_mysql = format!(
        "SELECT {} FROM {}{} ORDER BY {} DESC",
        mysql_select_fields, tbl_mysql, soft_all_mysql, pk_mysql
    );
    let sql_all_sqlite = format!(
        "SELECT {} FROM {}{} ORDER BY {} DESC",
        select_fields, tbl_pg, soft_all_pg, pk_pg
    );

    let sql_insert_pg = format!(
        "INSERT INTO {} ({}) VALUES ({}) RETURNING {}",
        tbl_pg, insert_sql_fields_pg, insert_placeholders_pg, pk_pg
    );
    let sql_insert_sqlite = format!(
        "INSERT INTO {} ({}) VALUES ({}) RETURNING {}",
        tbl_pg, insert_sql_fields_pg, insert_placeholders_q, pk_pg
    );
    let sql_insert_mysql = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        tbl_mysql, insert_sql_fields_mysql, insert_placeholders_q
    );
    let sql_insert_mssql = format!(
        "INSERT INTO {} ({}) OUTPUT INSERTED.{} VALUES ({})",
        tbl_mssql, insert_sql_fields_mssql, pk_mssql, insert_placeholders_mssql
    );

    let updated_clause_pg = if has_updated_at { ", \"updated_at\" = CURRENT_TIMESTAMP" } else { "" };
    let updated_clause_mysql = if has_updated_at { ", `updated_at` = CURRENT_TIMESTAMP" } else { "" };
    let updated_clause_mssql = if has_updated_at { ", [updated_at] = CURRENT_TIMESTAMP" } else { "" };

    let sql_update_pg = format!(
        "UPDATE {} SET {}{} WHERE {} = ${}",
        tbl_pg, update_set_pg, updated_clause_pg, pk_pg, update_pk_pg_idx
    );
    let sql_update_other = format!(
        "UPDATE {} SET {}{} WHERE {} = ?",
        tbl_pg, update_set_q, updated_clause_pg, pk_pg
    );
    let sql_update_mysql = format!(
        "UPDATE {} SET {}{} WHERE {} = ?",
        tbl_mysql, update_set_mysql, updated_clause_mysql, pk_mysql
    );
    let sql_update_mssql = format!(
        "UPDATE {} SET {}{} WHERE {} = @p{}",
        tbl_mssql, update_set_mssql, updated_clause_mssql, pk_mssql, update_pk_pg_idx
    );

    let (sql_delete_pg, sql_delete_other, sql_delete_mysql, sql_delete_mssql) = if has_deleted_at {
        (
            format!("UPDATE {} SET \"deleted_at\" = CURRENT_TIMESTAMP WHERE {} = $1 AND \"deleted_at\" IS NULL", tbl_pg, pk_pg),
            format!("UPDATE {} SET \"deleted_at\" = CURRENT_TIMESTAMP WHERE {} = ? AND \"deleted_at\" IS NULL", tbl_pg, pk_pg),
            format!("UPDATE {} SET `deleted_at` = CURRENT_TIMESTAMP WHERE {} = ? AND `deleted_at` IS NULL", tbl_mysql, pk_mysql),
            format!("UPDATE {} SET [deleted_at] = CURRENT_TIMESTAMP WHERE {} = @p1 AND [deleted_at] IS NULL", tbl_mssql, pk_mssql),
        )
    } else {
        (
            format!("DELETE FROM {} WHERE {} = $1", tbl_pg, pk_pg),
            format!("DELETE FROM {} WHERE {} = ?", tbl_pg, pk_pg),
            format!("DELETE FROM {} WHERE {} = ?", tbl_mysql, pk_mysql),
            format!("DELETE FROM {} WHERE {} = @p1", tbl_mssql, pk_mssql),
        )
    };

    // ── Positional row decode (zero column-name hash lookups) ──────────────────
    let mut eager_idx = 0usize;
    let positional_fields: Vec<_> = field_metas.iter().map(|(_, ident, _, is_lazy)| {
        if *is_lazy {
            quote! { #ident: ::std::default::Default::default() }
        } else {
            let idx = eager_idx;
            eager_idx += 1;
            quote! { #ident: #krate::sqlx::Row::try_get(row, #idx)? }
        }
    }).collect();
    let mut eager_idx_pg = 0usize;
    let positional_fields_tokio_pg: Vec<_> = field_metas.iter().map(|(_, ident, _, is_lazy)| {
        if *is_lazy {
            quote! { #ident: ::std::default::Default::default() }
        } else {
            let idx = eager_idx_pg;
            eager_idx_pg += 1;
            quote! { #ident: #krate::database::row_decoder::try_get_tokio_pg_field(row, #idx)? }
        }
    }).collect();
    let _positional_fields = &positional_fields;

    // ── Lenient row decode (MySQL DATE/TIME/DATETIME/TIMESTAMP/TEXT/BLOB, BIGINT UNSIGNED, TINYINT) ──
    let build_lenient_fields = |prefix: &str| -> Vec<proc_macro2::TokenStream> {
        field_metas
            .iter()
            .map(|(col_name, ident, ty, is_lazy)| {
                if *is_lazy {
                    return quote! {
                        #ident: ::std::default::Default::default()
                    };
                }
                let ty_str = quote!(#ty).to_string().replace(' ', "");
                let fn_suffix = match ty_str.as_str() {
                    "String" => Some("string_lenient"),
                    "Option<String>" => Some("opt_string_lenient"),
                    "i64" => Some("i64_lenient"),
                    "Option<i64>" => Some("opt_i64_lenient"),
                    "i32" => Some("i32_lenient"),
                    "Option<i32>" => Some("opt_i32_lenient"),
                    "u64" => Some("u64_lenient"),
                    "Option<u64>" => Some("opt_u64_lenient"),
                    "u32" => Some("u32_lenient"),
                    "Option<u32>" => Some("opt_u32_lenient"),
                    "Decimal" | "rust_decimal::Decimal" => Some("decimal_lenient"),
                    "Option<Decimal>" | "Option<rust_decimal::Decimal>" => Some("opt_decimal_lenient"),
                    "NaiveDate" | "chrono::NaiveDate" => Some("naive_date_lenient"),
                    "Option<NaiveDate>" | "Option<chrono::NaiveDate>" => Some("opt_naive_date_lenient"),
                    "NaiveDateTime" | "chrono::NaiveDateTime" => Some("naive_datetime_lenient"),
                    "Option<NaiveDateTime>" | "Option<chrono::NaiveDateTime>" => Some("opt_naive_datetime_lenient"),
                    "DateTime<Utc>" | "chrono::DateTime<chrono::Utc>" | "chrono::DateTime<Utc>" => Some("datetime_utc_lenient"),
                    "Option<DateTime<Utc>>" | "Option<chrono::DateTime<chrono::Utc>>" | "Option<chrono::DateTime<Utc>>" => Some("opt_datetime_utc_lenient"),
                    "serde_json::Value" => Some("json_value_lenient"),
                    "Option<serde_json::Value>" => Some("opt_json_value_lenient"),
                    "bool" => Some("bool_lenient"),
                    "Option<bool>" => Some("opt_bool_lenient"),
                    "f64" => Some("f64_lenient"),
                    "Option<f64>" => Some("opt_f64_lenient"),
                    "Vec<u8>" => Some("bytes_lenient"),
                    "Option<Vec<u8>>" => Some("opt_bytes_lenient"),
                    _ => None,
                };
                if let Some(suffix) = fn_suffix {
                    let fn_ident = quote::format_ident!("try_get_{}{}", prefix, suffix);
                    quote! {
                        #ident: #krate::database::row_decoder::#fn_ident(row, #col_name)?
                    }
                } else {
                    quote! {
                        #ident: #krate::sqlx::Row::try_get(row, #col_name)?
                    }
                }
            })
            .collect()
    };
    let lenient_any_fields = &build_lenient_fields("");
    let lenient_mysql_fields = &build_lenient_fields("mysql_");
    let lenient_pg_fields = &build_lenient_fields("pg_");
    let lenient_sqlite_fields = &build_lenient_fields("sqlite_");
    let _update_bindings = &update_bindings;
    let _insert_bindings_pg = &insert_bindings_pg;
    let _insert_bindings_other = &insert_bindings_other;

    // ── Typed Column<Self, T> constants ───────────────────────────────────────
    let typed_col_consts = field_metas.iter().map(|(col_name, ident, ty, _)| {
        let raw_ident = ident.to_string();
        let clean = raw_ident.strip_prefix("r#").unwrap_or(&raw_ident);
        let upper = clean.to_ascii_uppercase();
        let const_name = if matches!(upper.as_str(), "TABLE" | "COLUMNS" | "HAS_SOFT_DELETES") {
            format!("COL_{}", upper)
        } else {
            upper
        };
        let const_ident = quote::format_ident!("{}", const_name);
        quote! {
            pub const #const_ident: #krate::database::typed::Column<Self, #ty> =
                #krate::database::typed::Column::new(#col_name);
        }
    });

    let expanded = quote! {
        #[automatically_derived]
        const _: () = {
            use #krate::__private::async_trait::async_trait as __pakem_async_trait;

            #[__pakem_async_trait]
            impl #krate::database::model::Model for #name {
            const TABLE: &'static str = #table_name;
            const HAS_SOFT_DELETES: bool = #has_deleted_at;
            const COLUMNS: &'static [&'static str] = &[#(#field_names),*];
            const LAZY_COLUMNS: &'static [&'static str] = &[#(#lazy_field_names),*];

            fn select_clause(kind: #krate::database::connection::DatabaseKind) -> &'static str {
                match kind {
                    #krate::database::connection::DatabaseKind::Postgres => #pg_select_fields,
                    #krate::database::connection::DatabaseKind::MySql => #mysql_select_fields,
                    _ => #select_fields,
                }
            }

            #krate::__pakem_if_sqlite! {
                #[inline]
                fn from_sqlite_row(row: &#krate::sqlx::sqlite::SqliteRow) -> Result<Self, #krate::__private::sqlx::Error> {
                    Ok(Self { #(#lenient_sqlite_fields),* })
                }
            }

            #krate::__pakem_if_postgres! {
                #[inline]
                fn from_pg_row(row: &#krate::sqlx::postgres::PgRow) -> Result<Self, #krate::__private::sqlx::Error> {
                    Ok(Self { #(#lenient_pg_fields),* })
                }
            }

            #krate::__pakem_if_pg_fast! {
                #[inline]
                fn from_tokio_pg_row(row: &#krate::tokio_postgres::Row) -> Result<Self, #krate::tokio_postgres::Error> {
                    Ok(Self { #(#positional_fields_tokio_pg),* })
                }
            }

            #krate::__pakem_if_mysql! {
                #[inline]
                fn from_mysql_row(row: &#krate::sqlx::mysql::MySqlRow) -> Result<Self, #krate::__private::sqlx::Error> {
                    Ok(Self { #(#lenient_mysql_fields),* })
                }
            }

            #krate::__pakem_if_any_fallback! {
                #[inline]
                fn from_any_row(row: &#krate::sqlx::any::AnyRow) -> Result<Self, #krate::__private::sqlx::Error> {
                    Ok(Self { #(#lenient_any_fields),* })
                }
            }

            fn primary_key(&self) -> i64 {
                self.#primary_key_ident as i64
            }

            async fn find(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<Self, #krate::__private::sqlx::Error> {
                if let Some(tx) = #krate::database::ambient::current_tx() {
                    return tx.model_find::<Self>(#sql_find_sqlite, #sql_find_pg, #sql_find_mysql, id).await;
                }
                match pool.kind {
                    #krate::database::connection::DatabaseKind::Postgres => {
                        #krate::__pakem_if_postgres! {
                            if let Some(ref pg_pool) = pool.pg_pool {
                                return #krate::sqlx::query(#sql_find_pg)
                                    .bind(id)
                                    .try_map(|row: #krate::sqlx::postgres::PgRow| {
                                        Self::from_pg_row(&row)
                                    })
                                    .fetch_one(pg_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_find_pg)
                                .bind(id)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_one(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Sqlite => {
                        #krate::__pakem_if_sqlite! {
                            if let Some(ref sqlite_pool) = pool.sqlite_pool {
                                return #krate::sqlx::query(#sql_find_sqlite)
                                    .bind(id)
                                    .try_map(|row: #krate::sqlx::sqlite::SqliteRow| {
                                        Self::from_sqlite_row(&row)
                                    })
                                    .fetch_one(sqlite_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_find_sqlite)
                                .bind(id)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_one(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::MySql => {
                        #krate::__pakem_if_mysql! {
                            if let Some(ref mysql_pool) = pool.mysql_pool {
                                return #krate::sqlx::query(#sql_find_mysql)
                                    .bind(id)
                                    .try_map(|row: #krate::sqlx::mysql::MySqlRow| {
                                        Self::from_mysql_row(&row)
                                    })
                                    .fetch_one(mysql_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_find_mysql)
                                .bind(id)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_one(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Mssql => {
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_find_mssql)
                                .bind(id)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_one(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                }
            }

            async fn all(pool: &#krate::database::connection::DatabasePool) -> Result<Vec<Self>, #krate::__private::sqlx::Error> {
                match pool.kind {
                    #krate::database::connection::DatabaseKind::Postgres => {
                        #krate::__pakem_if_postgres! {
                            if let Some(ref pg_pool) = pool.pg_pool {
                                return #krate::sqlx::query(#sql_all_pg)
                                    .try_map(|row: #krate::sqlx::postgres::PgRow| {
                                        Self::from_pg_row(&row)
                                    })
                                    .fetch_all(pg_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_all_pg)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_all(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Sqlite => {
                        #krate::__pakem_if_sqlite! {
                            if let Some(ref sqlite_pool) = pool.sqlite_pool {
                                return #krate::sqlx::query(#sql_all_sqlite)
                                    .try_map(|row: #krate::sqlx::sqlite::SqliteRow| {
                                        Self::from_sqlite_row(&row)
                                    })
                                    .fetch_all(sqlite_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_all_sqlite)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_all(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::MySql => {
                        #krate::__pakem_if_mysql! {
                            if let Some(ref mysql_pool) = pool.mysql_pool {
                                return #krate::sqlx::query(#sql_all_mysql)
                                    .try_map(|row: #krate::sqlx::mysql::MySqlRow| {
                                        Self::from_mysql_row(&row)
                                    })
                                    .fetch_all(mysql_pool)
                                    .await;
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_all_mysql)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_all(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Mssql => {
                        #krate::__pakem_if_any_fallback! {
                            return #krate::sqlx::query(#sql_all_sqlite)
                                .try_map(|row: #krate::sqlx::any::AnyRow| Self::from_any_row(&row))
                                .fetch_all(&pool.pool)
                                .await;
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                }
            }

            /// Simpan record ke database. Jika record memiliki ID > 0, lakukan UPDATE. Jika ID == 0, lakukan INSERT.
            async fn save(&self, pool: &#krate::database::connection::DatabasePool) -> Result<i64, #krate::__private::sqlx::Error> {
                if let Some(tx) = #krate::database::ambient::current_tx() {
                    #krate::database::ambient::warn_if_ambient_tx_write("Model::save");
                    if self.#primary_key_ident > 0 {
                        tx.model_update_binds(
                            #sql_update_other,
                            #sql_update_pg,
                            #sql_update_mysql,
                            &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                        ).await?;
                        return Ok(self.#primary_key_ident as i64);
                    } else {
                        return tx.model_insert_binds(
                            #sql_insert_sqlite,
                            #sql_insert_pg,
                            #sql_insert_mysql,
                            &[#(#insert_field_refs),*],
                        ).await;
                    }
                }
                if self.#primary_key_ident > 0 {
                    match pool.kind {
                        #krate::database::connection::DatabaseKind::Postgres => {
                            #krate::__pakem_if_postgres! {
                                if let Some(ref pg_pool) = pool.pg_pool {
                                    let mut args = #krate::sqlx::postgres::PgArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::postgres::Postgres>(
                                        &mut args,
                                        &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                    )?;
                                    #krate::sqlx::query_with(#sql_update_pg, args)
                                        .execute(pg_pool)
                                        .await?;
                                    return Ok(self.#primary_key_ident as i64);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                )?;
                                #krate::sqlx::query_with::<#krate::sqlx::Any, _>(#sql_update_pg, args)
                                    .execute(&pool.pool)
                                    .await?;
                                return Ok(self.#primary_key_ident as i64);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::Sqlite => {
                            #krate::__pakem_if_sqlite! {
                                if let Some(ref sqlite_pool) = pool.sqlite_pool {
                                    let mut args = #krate::sqlx::sqlite::SqliteArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::sqlite::Sqlite>(
                                        &mut args,
                                        &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                    )?;
                                    #krate::sqlx::query_with(#sql_update_other, args)
                                        .execute(sqlite_pool)
                                        .await?;
                                    return Ok(self.#primary_key_ident as i64);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                )?;
                                #krate::sqlx::query_with::<#krate::sqlx::Any, _>(#sql_update_other, args)
                                    .execute(&pool.pool)
                                    .await?;
                                return Ok(self.#primary_key_ident as i64);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::MySql => {
                            #krate::__pakem_if_mysql! {
                                if let Some(ref mysql_pool) = pool.mysql_pool {
                                    let mut args = #krate::sqlx::mysql::MySqlArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::mysql::MySql>(
                                        &mut args,
                                        &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                    )?;
                                    #krate::sqlx::query_with(#sql_update_mysql, args)
                                        .execute(mysql_pool)
                                        .await?;
                                    return Ok(self.#primary_key_ident as i64);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                )?;
                                #krate::sqlx::query_with::<#krate::sqlx::Any, _>(#sql_update_mysql, args)
                                    .execute(&pool.pool)
                                    .await?;
                                return Ok(self.#primary_key_ident as i64);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::Mssql => {
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#update_field_refs,)* &(self.#primary_key_ident as i64) as &dyn #krate::database::row_decoder::ToModelBind],
                                )?;
                                #krate::sqlx::query_with::<#krate::sqlx::Any, _>(#sql_update_mssql, args)
                                    .execute(&pool.pool)
                                    .await?;
                                return Ok(self.#primary_key_ident as i64);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                    }
                } else {
                    match pool.kind {
                        #krate::database::connection::DatabaseKind::Postgres => {
                            #krate::__pakem_if_postgres! {
                                if let Some(ref pg_pool) = pool.pg_pool {
                                    let mut args = #krate::sqlx::postgres::PgArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::postgres::Postgres>(
                                        &mut args,
                                        &[#(#insert_field_refs),*],
                                    )?;
                                    let row: (i64,) = #krate::sqlx::query_as_with(#sql_insert_pg, args)
                                        .fetch_one(pg_pool)
                                        .await?;
                                    return Ok(row.0);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#insert_field_refs),*],
                                )?;
                                let row: (i64,) = #krate::sqlx::query_as_with::<#krate::sqlx::Any, _, _>(#sql_insert_pg, args)
                                    .fetch_one(&pool.pool)
                                    .await?;
                                return Ok(row.0);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::Sqlite => {
                            #krate::__pakem_if_sqlite! {
                                if let Some(ref sqlite_pool) = pool.sqlite_pool {
                                    let mut args = #krate::sqlx::sqlite::SqliteArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::sqlite::Sqlite>(
                                        &mut args,
                                        &[#(#insert_field_refs),*],
                                    )?;
                                    let row: (i64,) = #krate::sqlx::query_as_with(#sql_insert_sqlite, args)
                                        .fetch_one(sqlite_pool)
                                        .await?;
                                    return Ok(row.0);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#insert_field_refs),*],
                                )?;
                                let row: (i64,) = #krate::sqlx::query_as_with::<#krate::sqlx::Any, _, _>(#sql_insert_sqlite, args)
                                    .fetch_one(&pool.pool)
                                    .await?;
                                return Ok(row.0);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::MySql => {
                            #krate::__pakem_if_mysql! {
                                if let Some(ref mysql_pool) = pool.mysql_pool {
                                    let mut args = #krate::sqlx::mysql::MySqlArguments::default();
                                    #krate::database::row_decoder::bind_model_fields_to_native::<#krate::sqlx::mysql::MySql>(
                                        &mut args,
                                        &[#(#insert_field_refs),*],
                                    )?;
                                    let res = #krate::sqlx::query_with(#sql_insert_mysql, args)
                                        .execute(mysql_pool)
                                        .await?;
                                    return Ok(res.last_insert_id() as i64);
                                }
                            }
                            #krate::__pakem_if_any_fallback! {
                                let mut conn = pool.pool.acquire().await?;
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#insert_field_refs),*],
                                )?;
                                let result = #krate::sqlx::query_with::<#krate::sqlx::Any, _>(#sql_insert_mysql, args)
                                    .execute(&mut *conn)
                                    .await?;
                                if let Some(inserted_id) = result.last_insert_id() {
                                    return Ok(inserted_id);
                                } else {
                                    let row: (i64,) = #krate::sqlx::query_as::<#krate::sqlx::Any, _>("SELECT CAST(LAST_INSERT_ID() AS SIGNED)")
                                        .fetch_one(&mut *conn)
                                        .await?;
                                    return Ok(row.0);
                                }
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                        #krate::database::connection::DatabaseKind::Mssql => {
                            #krate::__pakem_if_any_fallback! {
                                let mut args = #krate::sqlx::any::AnyArguments::default();
                                #krate::database::row_decoder::bind_model_fields_to_any(
                                    &mut args,
                                    &[#(#insert_field_refs),*],
                                )?;
                                let row: (i64,) = #krate::sqlx::query_as_with::<#krate::sqlx::Any, _, _>(#sql_insert_mssql, args)
                                    .fetch_one(&pool.pool)
                                    .await?;
                                return Ok(row.0);
                            }
                            #krate::__pakem_if_not_any_fallback! {
                                Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                            }
                        }
                    }
                }
            }

            async fn delete(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<bool, #krate::__private::sqlx::Error> {
                if let Some(tx) = #krate::database::ambient::current_tx() {
                    #krate::database::ambient::warn_if_ambient_tx_write("Model::delete");
                    return tx.model_delete(#sql_delete_other, #sql_delete_pg, id).await;
                }
                match pool.kind {
                    #krate::database::connection::DatabaseKind::Postgres => {
                        #krate::__pakem_if_postgres! {
                            if let Some(ref pg_pool) = pool.pg_pool {
                                let res = #krate::sqlx::query(#sql_delete_pg)
                                    .bind(id)
                                    .execute(pg_pool)
                                    .await?;
                                return Ok(res.rows_affected() > 0);
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            let res = #krate::sqlx::query(#sql_delete_pg)
                                .bind(id)
                                .execute(&pool.pool)
                                .await?;
                            return Ok(res.rows_affected() > 0);
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Sqlite => {
                        #krate::__pakem_if_sqlite! {
                            if let Some(ref sqlite_pool) = pool.sqlite_pool {
                                let res = #krate::sqlx::query(#sql_delete_other)
                                    .bind(id)
                                    .execute(sqlite_pool)
                                    .await?;
                                return Ok(res.rows_affected() > 0);
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            let res = #krate::sqlx::query(#sql_delete_other)
                                .bind(id)
                                .execute(&pool.pool)
                                .await?;
                            return Ok(res.rows_affected() > 0);
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::MySql => {
                        #krate::__pakem_if_mysql! {
                            if let Some(ref mysql_pool) = pool.mysql_pool {
                                let res = #krate::sqlx::query(#sql_delete_mysql)
                                    .bind(id)
                                    .execute(mysql_pool)
                                    .await?;
                                return Ok(res.rows_affected() > 0);
                            }
                        }
                        #krate::__pakem_if_any_fallback! {
                            let res = #krate::sqlx::query(#sql_delete_mysql)
                                .bind(id)
                                .execute(&pool.pool)
                                .await?;
                            return Ok(res.rows_affected() > 0);
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                    #krate::database::connection::DatabaseKind::Mssql => {
                        #krate::__pakem_if_any_fallback! {
                            let res = #krate::sqlx::query(#sql_delete_mssql)
                                .bind(id)
                                .execute(&pool.pool)
                                .await?;
                            return Ok(res.rows_affected() > 0);
                        }
                        #krate::__pakem_if_not_any_fallback! {
                            Err(#krate::database::connection::DatabasePool::no_native_pool_err(pool.kind))
                        }
                    }
                }
            }
        }
        };

        #[allow(dead_code, non_upper_case_globals)]
        impl #name {
            #(#typed_col_consts)*

            /// Ambil semua record aktif (`Model::all()`).
            pub async fn all(pool: &#krate::database::connection::DatabasePool) -> Result<Vec<Self>, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::all(pool).await
            }

            /// Ambil satu record berdasarkan ID. Mengembalikan `Ok(Some(item))` jika ada, `Ok(None)` jika tidak ada (`Model::find(id)`).
            pub async fn find(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<Option<Self>, #krate::__private::sqlx::Error> {
                match <Self as #krate::database::model::Model>::find(pool, id).await {
                    Ok(item) => Ok(Some(item)),
                    Err(#krate::__private::sqlx::Error::RowNotFound) => Ok(None),
                    Err(e) => Err(e),
                }
            }

            /// Ambil satu record atau error jika tidak ada (`Model::find_or_fail(id)`).
            pub async fn find_or_fail(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<Self, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::find(pool, id).await
            }

            /// Hapus record berdasarkan primary key (`Model::destroy(id)`).
            pub async fn destroy(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::delete(pool, id).await
            }

            /// Mulai `QueryBuilder` dinamis (`Model::query()`).
            pub fn query<'a>(pool: &'a #krate::database::connection::DatabasePool) -> #krate::database::orm::QueryBuilder<'a, Self> {
                <Self as #krate::database::model::Model>::query(pool)
            }

            /// Mulai NativeQueryBuilder (SqlitePool/PgPool/MySqlPool + positional decode, tanpa sqlx::Any)
            pub fn native<'a>(pool: &'a #krate::database::connection::DatabasePool) -> #krate::database::native::NativeQueryBuilder<'a, Self> {
                <Self as #krate::database::model::Model>::native(pool)
            }

            /// Query dengan kondisi `WHERE column = value` (`Model::where_eq(col, val)`).
            pub fn where_eq<'a, V>(pool: &'a #krate::database::connection::DatabasePool, column: &'a str, value: V) -> #krate::database::orm::QueryBuilder<'a, Self>
            where
                V: Into<#krate::database::cond::Value>,
            {
                <Self as #krate::database::model::Model>::where_eq(pool, column, value)
            }

            /// Shortcut untuk `ORDER BY created_at DESC` (`Model::latest()`).
            pub fn latest<'a>(pool: &'a #krate::database::connection::DatabasePool) -> #krate::database::orm::QueryBuilder<'a, Self> {
                <Self as #krate::database::model::Model>::latest(pool)
            }

            /// Shortcut `WHERE EXISTS` relasi (`Model::where_has`).
            pub fn where_has<'a>(
                pool: &'a #krate::database::connection::DatabasePool,
                relation_table: &'a str,
                foreign_key: &'a str,
                local_key: &'a str,
            ) -> #krate::database::orm::QueryBuilder<'a, Self> {
                <Self as #krate::database::model::Model>::where_has(pool, relation_table, foreign_key, local_key)
            }

            /// Shortcut `WHERE NOT EXISTS` relasi (`Model::where_doesnt_have`).
            pub fn where_doesnt_have<'a>(
                pool: &'a #krate::database::connection::DatabasePool,
                relation_table: &'a str,
                foreign_key: &'a str,
                local_key: &'a str,
            ) -> #krate::database::orm::QueryBuilder<'a, Self> {
                <Self as #krate::database::model::Model>::where_doesnt_have(pool, relation_table, foreign_key, local_key)
            }

            /// Paginasi data langsung dari model (`Model::paginate(db, page, per_page)`).
            pub async fn paginate(
                pool: &#krate::database::connection::DatabasePool,
                page: usize,
                per_page: usize,
            ) -> Result<#krate::database::orm::LengthAwarePaginator<Self>, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::paginate(pool, page, per_page).await
            }

            /// Hitung total record aktif (`Model::count()`).
            pub async fn count(pool: &#krate::database::connection::DatabasePool) -> Result<i64, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::count(pool).await
            }

            /// Simpan perubahan pada instance record ini ke database (`model.save()`).
            pub async fn save(&self, pool: &#krate::database::connection::DatabasePool) -> Result<i64, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::save(self, pool).await
            }

            /// Buat & simpan record baru ke database, lalu kembalikan instance model dengan primary key terisi (`Model::create()`).
            pub async fn create(
                pool: &#krate::database::connection::DatabasePool,
                mut data: Self,
            ) -> Result<Self, #krate::__private::sqlx::Error> {
                let id = data.save(pool).await?;
                data.#primary_key_ident = id as _;
                Ok(data)
            }

            /// Soft delete instance record ini (`model.delete()`).
            pub async fn delete(&self, pool: &#krate::database::connection::DatabasePool) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::delete(pool, self.#primary_key_ident as i64).await
            }

            /// Soft delete instance record ini (`model.soft_delete()`).
            pub async fn soft_delete(&self, pool: &#krate::database::connection::DatabasePool) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::delete(pool, self.#primary_key_ident as i64).await
            }

            /// Pulihkan instance record ini dari soft delete (`model.restore()`).
            pub async fn restore(&self, pool: &#krate::database::connection::DatabasePool) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::restore(pool, self.#primary_key_ident as i64).await
            }

            /// Hapus permanen instance record ini dari database (`model.force_delete()`).
            pub async fn force_delete(&self, pool: &#krate::database::connection::DatabasePool) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::force_delete(pool, self.#primary_key_ident as i64).await
            }

            /// Pulihkan record berdasarkan ID (`Model::restore(id)`).
            pub async fn restore_by_id(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::restore(pool, id).await
            }

            /// Hapus permanen record berdasarkan ID (`Model::force_delete(id)`).
            pub async fn force_delete_by_id(pool: &#krate::database::connection::DatabasePool, id: i64) -> Result<bool, #krate::__private::sqlx::Error> {
                <Self as #krate::database::model::Model>::force_delete(pool, id).await
            }

            /// Relasi Has Many (`has_many`).
            pub async fn has_many<R>(&self, pool: &#krate::database::connection::DatabasePool, foreign_key: &str) -> Result<Vec<R>, #krate::__private::sqlx::Error>
            where
                R: #krate::database::model::Model,
            {
                <Self as #krate::database::model::Model>::has_many::<R>(pool, foreign_key, self.#primary_key_ident as i64).await
            }

            /// Relasi Has One (`has_one`).
            pub async fn has_one<R>(&self, pool: &#krate::database::connection::DatabasePool, foreign_key: &str) -> Result<R, #krate::__private::sqlx::Error>
            where
                R: #krate::database::model::Model,
            {
                <Self as #krate::database::model::Model>::has_one::<R>(pool, foreign_key, self.#primary_key_ident as i64).await
            }

            /// Relasi Belongs To (`belongs_to`).
            pub async fn belongs_to<R>(&self, pool: &#krate::database::connection::DatabasePool, foreign_key_id: i64) -> Result<R, #krate::__private::sqlx::Error>
            where
                R: #krate::database::model::Model,
            {
                <Self as #krate::database::model::Model>::belongs_to::<R>(pool, foreign_key_id).await
            }

            /// Relasi Belongs To Many (`belongs_to_many`).
            pub async fn belongs_to_many<R>(
                &self,
                pool: &#krate::database::connection::DatabasePool,
                pivot_table: &str,
                foreign_key: &str,
                related_key: &str,
            ) -> Result<Vec<R>, #krate::__private::sqlx::Error>
            where
                R: #krate::database::model::Model,
            {
                <Self as #krate::database::model::Model>::belongs_to_many::<R>(
                    pool,
                    pivot_table,
                    foreign_key,
                    related_key,
                    self.#primary_key_ident as i64,
                ).await
            }
        }

        #krate::__pakem_if_any_fallback! {
            #[automatically_derived]
            impl<'r> #krate::sqlx::FromRow<'r, #krate::sqlx::any::AnyRow> for #name {
                fn from_row(row: &'r #krate::sqlx::any::AnyRow) -> ::std::result::Result<Self, #krate::__private::sqlx::Error> {
                    <Self as #krate::database::model::Model>::from_any_row(row)
                }
            }
        }

        #krate::__pakem_if_sqlite! {
            #[automatically_derived]
            impl<'r> #krate::sqlx::FromRow<'r, #krate::sqlx::sqlite::SqliteRow> for #name {
                fn from_row(row: &'r #krate::sqlx::sqlite::SqliteRow) -> ::std::result::Result<Self, #krate::__private::sqlx::Error> {
                    <Self as #krate::database::model::Model>::from_sqlite_row(row)
                }
            }
        }

        #krate::__pakem_if_postgres! {
            #[automatically_derived]
            impl<'r> #krate::sqlx::FromRow<'r, #krate::sqlx::postgres::PgRow> for #name {
                fn from_row(row: &'r #krate::sqlx::postgres::PgRow) -> ::std::result::Result<Self, #krate::__private::sqlx::Error> {
                    <Self as #krate::database::model::Model>::from_pg_row(row)
                }
            }
        }

        #krate::__pakem_if_mysql! {
            #[automatically_derived]
            impl<'r> #krate::sqlx::FromRow<'r, #krate::sqlx::mysql::MySqlRow> for #name {
                fn from_row(row: &'r #krate::sqlx::mysql::MySqlRow) -> ::std::result::Result<Self, #krate::__private::sqlx::Error> {
                    <Self as #krate::database::model::Model>::from_mysql_row(row)
                }
            }
        }
    };

    let is_pakem_crate = krate
        .segments
        .last()
        .is_some_and(|seg| seg.ident == "pakem");

    let phase9_impls = if is_pakem_crate {
        let route_lookup = if let Some(ref rk) = explicit_route_key {
            quote! {
                <Self as #krate::database::model::Model>::query(ctx.db())
                    .where_eq(#rk, raw)
                    .first()
                    .await
                    .map_err(#krate::__private::AppError::DatabaseError)?
            }
        } else {
            let pk_col = primary_key_field.clone();
            quote! {
                let id_val = raw.parse::<i64>().map_err(|_| {
                    #krate::__private::AppError::BadRequest(
                        ::std::string::String::from(concat!(
                            "Parameter rute tidak valid untuk ",
                            stringify!(#name)
                        ))
                    )
                })?;
                <Self as #krate::database::model::Model>::query(ctx.db())
                    .where_eq(#pk_col, id_val)
                    .first()
                    .await
                    .map_err(#krate::__private::AppError::DatabaseError)?
            }
        };

        quote! {
            #[automatically_derived]
            impl #krate::__private::IntoReply for #name {
                fn into_reply(self) -> #krate::__private::Reply {
                    #krate::__private::reply_data(self)
                }
            }

            #[automatically_derived]
            impl #krate::__private::FromRoute for #name {
                async fn from_route(
                    _name: &str,
                    raw: &str,
                    ctx: &#krate::__private::Ctx,
                ) -> ::std::result::Result<Self, #krate::__private::AppError> {
                    let found = { #route_lookup };
                    found.ok_or_else(|| {
                        #krate::__private::AppError::NotFound(
                            ::std::string::String::from(concat!(
                                stringify!(#name),
                                " tidak ditemukan"
                            ))
                        )
                    })
                }
            }
        }
    } else {
        quote!()
    };

    Ok(quote! {
        #expanded
        #phase9_impls
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rejects_enum_with_spanned_error() {
        let input: syn::DeriveInput = syn::parse_quote! {
            enum NotAStruct { A, B }
        };
        let err = expand_pakem_model(&input).unwrap_err();
        assert!(err.to_string().contains("struct"));
    }

    #[test]
    fn test_rejects_tuple_struct_with_spanned_error() {
        let input: syn::DeriveInput = syn::parse_quote! {
            struct TupleStruct(i64, String);
        };
        let err = expand_pakem_model(&input).unwrap_err();
        assert!(err.to_string().contains("named fields"));
    }

    #[test]
    fn test_rejects_unknown_pakem_attribute() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[pakem(tabel = "users")]
            struct User { id: i64 }
        };
        let err = expand_pakem_model(&input).unwrap_err();
        assert!(err.to_string().contains("tidak dikenal"));
    }

    #[test]
    fn test_rejects_invalid_table_name() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[table("users; DROP TABLE users")]
            struct User { id: i64 }
        };
        let err = expand_pakem_model(&input).unwrap_err();
        assert!(err.to_string().contains("tidak valid"));
    }

    #[test]
    fn test_rejects_invalid_column_attribute() {
        let input: syn::DeriveInput = syn::parse_quote! {
            struct User {
                id: i64,
                #[column(123)]
                name: String,
            }
        };
        assert!(expand_pakem_model(&input).is_err());
    }

    #[test]
    fn test_legacy_vs_snake_plural_naming() {
        let legacy: syn::DeriveInput = syn::parse_quote! {
            struct BlogPost { id: i64 }
        };
        let legacy_ts = expand_pakem_model(&legacy).unwrap().to_string();
        assert!(legacy_ts.contains("\"blogposts\""));

        let snake: syn::DeriveInput = syn::parse_quote! {
            #[pakem(naming = "snake_plural")]
            struct BlogPost { id: i64 }
        };
        let snake_ts = expand_pakem_model(&snake).unwrap().to_string();
        assert!(snake_ts.contains("\"blog_posts\""));
    }

    #[test]
    fn test_is_int_or_bool_type_ast() {
        let ty_i64: syn::Type = syn::parse_quote!(i64);
        let ty_opt_bool: syn::Type = syn::parse_quote!(Option<bool>);
        let ty_string: syn::Type = syn::parse_quote!(String);
        assert!(is_int_or_bool_type(&ty_i64));
        assert!(is_int_or_bool_type(&ty_opt_bool));
        assert!(!is_int_or_bool_type(&ty_string));
    }

    #[test]
    fn test_pakem_form_rejects_unknown_rule() {
        let item: syn::ItemStruct = syn::parse_quote! {
            struct BadForm {
                #[rule("required|bogus_rule")]
                name: String,
            }
        };
        let err = expand_pakem_form(item).unwrap_err();
        assert!(err.to_string().contains("tidak dikenal"));
    }

    #[test]
    fn test_p1_emits_typed_columns_and_zero_runtime_format_sql() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[table("users")]
            struct User {
                id: i64,
                email: String,
            }
        };
        let ts = expand_pakem_model(&input).unwrap().to_string();
        assert!(ts.contains("pub const ID : :: pakem :: database :: typed :: Column < Self , i64 >"));
        assert!(ts.contains("pub const EMAIL : :: pakem :: database :: typed :: Column < Self , String >"));
        assert!(!ts.contains("format !"), "Generated model code must not use runtime format!");
    }

    #[test]
    fn test_p5_custom_crate_attribute() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[pakem(table = "users", crate = "::my_orm")]
            struct User {
                id: i64,
                email: String,
            }
        };
        let ts = expand_pakem_model(&input).unwrap().to_string();
        assert!(ts.contains("impl :: my_orm :: database :: model :: Model for User"));
        assert!(ts.contains("pub const EMAIL : :: my_orm :: database :: typed :: Column < Self , String >"));
    }
}
