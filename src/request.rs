use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use std::collections::{HashMap, HashSet};
use syn::parse::{Parse, ParseStream};
use syn::{
    Ident, ItemStruct, LitStr, Result, Token, Type, parenthesized,
};

const KNOWN_RULES: &[&str] = &[
    "required",
    "nullable",
    "sometimes",
    "string",
    "integer",
    "numeric",
    "boolean",
    "array",
    "min",
    "max",
    "between",
    "size",
    "email",
    "url",
    "uuid",
    "ip",
    "json",
    "date",
    "date_format",
    "before",
    "after",
    "in",
    "not_in",
    "regex",
    "alpha",
    "alpha_num",
    "digits",
    "starts_with",
    "ends_with",
    "confirmed",
    "same",
    "different",
    "unique",
    "exists",
    "nik",
    "npwp",
    "phone_id",
    "image",
    "max_kb",
    "mimes",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    String,
    Numeric,
    Vec,
    Bool,
    Other,
}

fn classify_type(ty: &Type) -> (FieldKind, bool) {
    let Type::Path(tp) = ty else {
        return (FieldKind::Other, false);
    };
    let Some(seg) = tp.path.segments.last() else {
        return (FieldKind::Other, false);
    };
    if seg.ident == "Option" {
        if let syn::PathArguments::AngleBracketed(ref args) = seg.arguments {
            if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
                let (kind, _) = classify_type(inner);
                return (kind, true);
            }
        }
        return (FieldKind::Other, true);
    }
    let name = seg.ident.to_string();
    let kind = match name.as_str() {
        "String" => FieldKind::String,
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
        | "u128" | "usize" | "f32" | "f64" => FieldKind::Numeric,
        "Vec" => FieldKind::Vec,
        "bool" => FieldKind::Bool,
        _ => FieldKind::Other,
    };
    (kind, false)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut dp = vec![vec![0usize; b_chars.len() + 1]; a_chars.len() + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a_chars.len() {
        for j in 1..=b_chars.len() {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[a_chars.len()][b_chars.len()]
}

fn suggest_rule(unknown: &str) -> &'static str {
    KNOWN_RULES
        .iter()
        .copied()
        .min_by_key(|cand| levenshtein(unknown, cand))
        .unwrap_or("required")
}

struct RulesAttrInput {
    raw: String,
    span: proc_macro2::Span,
    messages: HashMap<String, String>,
}

impl Parse for RulesAttrInput {
    fn parse(input: ParseStream) -> Result<Self> {
        let lit: LitStr = input.parse()?;
        let mut messages = HashMap::new();
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if !input.is_empty() {
                let kw: Ident = input.parse()?;
                if kw != "messages" {
                    return Err(syn::Error::new_spanned(
                        kw,
                        "argumen kedua #[rules] hanya boleh `messages(\"aturan\" = \"pesan\")`",
                    ));
                }
                let content;
                parenthesized!(content in input);
                while !content.is_empty() {
                    let rule_key: LitStr = content.parse()?;
                    content.parse::<Token![=]>()?;
                    let msg_val: LitStr = content.parse()?;
                    messages.insert(rule_key.value(), msg_val.value());
                    if content.peek(Token![,]) {
                        content.parse::<Token![,]>()?;
                    } else {
                        break;
                    }
                }
            }
        }
        Ok(Self {
            raw: lit.value(),
            span: lit.span(),
            messages,
        })
    }
}

struct AuthorizeStructArgs {
    perms: Vec<String>,
}

impl Parse for AuthorizeStructArgs {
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
        Ok(Self { perms })
    }
}

#[derive(Default)]
struct RequestStructArgs {
    model: Option<Type>,
    publishable: bool,
}

impl Parse for RequestStructArgs {
    fn parse(input: ParseStream) -> Result<Self> {
        let mut out = Self::default();
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            if key == "model" {
                input.parse::<Token![=]>()?;
                out.model = Some(input.parse()?);
            } else if key == "publishable" {
                out.publishable = true;
            } else {
                return Err(syn::Error::new_spanned(
                    key,
                    "argumen #[request] hanya mendukung `model = NamaModel` dan `publishable`",
                ));
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            } else {
                break;
            }
        }
        Ok(out)
    }
}

fn is_upload_type(ty: &Type) -> (bool, bool) {
    let Type::Path(tp) = ty else {
        return (false, false);
    };
    let Some(last) = tp.path.segments.last() else {
        return (false, false);
    };
    if last.ident == "Upload" {
        return (true, false);
    }
    if last.ident == "Option" {
        if let syn::PathArguments::AngleBracketed(ab) = &last.arguments {
            if let Some(syn::GenericArgument::Type(Type::Path(inner))) = ab.args.first() {
                if inner.path.segments.last().is_some_and(|s| s.ident == "Upload") {
                    return (true, true);
                }
            }
        }
    }
    (false, false)
}

pub fn expand_request(attr: TokenStream2, item: TokenStream2) -> Result<TokenStream2> {
    let req_args: RequestStructArgs = if attr.is_empty() {
        RequestStructArgs::default()
    } else {
        syn::parse2(attr)?
    };

    let mut input_struct: ItemStruct = syn::parse2(item)?;
    if !input_struct.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input_struct.generics,
            "#[request] belum mendukung struct dengan generic parameters",
        ));
    }

    // Ambil #[authorize("...")] pada struct jika ada
    let mut struct_perms = Vec::new();
    let mut kept_struct_attrs = Vec::new();
    for a in input_struct.attrs.drain(..) {
        if a.path().is_ident("authorize") {
            let parsed: AuthorizeStructArgs = a.parse_args()?;
            struct_perms.extend(parsed.perms);
        } else {
            kept_struct_attrs.push(a);
        }
    }
    input_struct.attrs = kept_struct_attrs;

    // Kumpulkan nama field yang tersedia untuk validasi lintas field ({self.id}, confirmed, same, dll.)
    let mut field_names = HashSet::new();
    let mut field_types: HashMap<String, (FieldKind, bool)> = HashMap::new();
    for f in &input_struct.fields {
        if let Some(ref ident) = f.ident {
            let name = ident.to_string();
            field_names.insert(name.clone());
            field_types.insert(name, classify_type(&f.ty));
        }
    }

    let mut checks = Vec::new();
    let mut upload_fields: Vec<(Ident, bool, Option<u64>)> = Vec::new();
    let mut text_fields: Vec<(Ident, Type, bool)> = Vec::new();
    #[cfg(feature = "manifest")]
    let mut manifest_fields: Vec<TokenStream2> = Vec::new();

    for f in &mut input_struct.fields {
        let Some(ref f_ident) = f.ident else {
            continue;
        };
        let f_name = f_ident.to_string();
        let (kind, is_opt) = classify_type(&f.ty);
        let (is_upload, upload_is_opt) = is_upload_type(&f.ty);

        let mut custom_label: Option<String> = None;
        let mut rule_specs: Vec<RulesAttrInput> = Vec::new();
        let mut kept_field_attrs = Vec::new();

        for a in f.attrs.drain(..) {
            if a.path().is_ident("label") {
                let lit: LitStr = a.parse_args()?;
                custom_label = Some(lit.value());
            } else if a.path().is_ident("rules") || a.path().is_ident("rule") {
                let parsed: RulesAttrInput = a.parse_args()?;
                rule_specs.push(parsed);
            } else {
                kept_field_attrs.push(a);
            }
        }
        f.attrs = kept_field_attrs;

        #[cfg(feature = "manifest")]
        {
            let rules_joined = rule_specs
                .iter()
                .map(|s| s.raw.as_str())
                .collect::<Vec<_>>()
                .join("|");
            let label_str = custom_label.as_deref().unwrap_or("");
            let is_required = rules_joined
                .split('|')
                .any(|r| r.trim() == "required")
                || (!is_opt && !rules_joined.split('|').any(|r| r.trim() == "nullable"));
            let ty_tok = manifest_input_type_tokens(&f.ty);
            manifest_fields.push(quote! {
                ::pakem::__private::InputMeta {
                    name: #f_name,
                    ty: #ty_tok,
                    required: #is_required,
                    rules: #rules_joined,
                    label: #label_str,
                    description: "",
                }
            });
        }

        if is_upload {
            let mut max_kb: Option<u64> = None;
            for spec in &rule_specs {
                for rule_token in spec.raw.split('|').map(str::trim).filter(|s| !s.is_empty()) {
                    let (rname, rarg) = match rule_token.split_once(':') {
                        Some((k, v)) => (k.trim(), Some(v.trim())),
                        None => (rule_token, None),
                    };
                    if !KNOWN_RULES.contains(&rname) {
                        let sugg = suggest_rule(rname);
                        return Err(syn::Error::new(
                            spec.span,
                            format!("aturan '{}' tidak dikenal, maksud Anda '{}'?", rname, sugg),
                        ));
                    }
                    if rname == "max_kb" {
                        let kb = rarg
                            .and_then(|v| v.parse::<u64>().ok())
                            .ok_or_else(|| syn::Error::new(spec.span, "max_kb membutuhkan angka KB, misal max_kb:2048"))?;
                        max_kb = Some(kb);
                    }
                }
            }
            upload_fields.push((f_ident.clone(), upload_is_opt, max_kb));
            continue;
        } else {
            text_fields.push((f_ident.clone(), f.ty.clone(), is_opt));
        }

        if rule_specs.is_empty() {
            continue;
        }

        let attr_expr = match custom_label {
            Some(ref lbl) => quote!(let __attr = #lbl.to_string();),
            None => quote!(let __attr = ::pakem::__private::humanize_attribute(#f_name);),
        };

        for spec in rule_specs {
            let parts: Vec<&str> = spec
                .raw
                .split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let nullable = parts.iter().any(|r| *r == "nullable" || *r == "sometimes");
            let mut field_checks = Vec::new();

            for rule_token in parts {
                let (rule_name, rule_arg) = match rule_token.split_once(':') {
                    Some((k, v)) => (k.trim(), Some(v.trim())),
                    None => (rule_token, None),
                };

                if !KNOWN_RULES.contains(&rule_name) {
                    let sugg = suggest_rule(rule_name);
                    return Err(syn::Error::new(
                        spec.span,
                        format!("aturan '{}' tidak dikenal, maksud Anda '{}'?", rule_name, sugg),
                    ));
                }

                let custom_msg = spec.messages.get(rule_name).cloned();
                let msg_expr = |key: &str, a1: Option<&str>, a2: Option<&str>| -> TokenStream2 {
                    if let Some(ref m) = custom_msg {
                        quote!(#m.to_string())
                    } else {
                        let a1_tok = match a1 {
                            Some(s) => quote!(::core::option::Option::Some(#s)),
                            None => quote!(::core::option::Option::None),
                        };
                        let a2_tok = match a2 {
                            Some(s) => quote!(::core::option::Option::Some(#s)),
                            None => quote!(::core::option::Option::None),
                        };
                        quote!(::pakem::__private::format_validation_message("id", #key, &__attr, #a1_tok, #a2_tok))
                    }
                };

                match rule_name {
                    "nullable" | "sometimes" | "string" | "integer" | "numeric" | "boolean"
                    | "array" => {}
                    "required" => {
                        let m = msg_expr("required", None, None);
                        if is_opt {
                            if kind == FieldKind::String {
                                field_checks.push(quote! {
                                    if __val_opt.as_ref().is_none_or(|v| v.trim().is_empty()) {
                                        __errs.add(#f_name, #m);
                                    }
                                });
                            } else if kind == FieldKind::Vec {
                                field_checks.push(quote! {
                                    if __val_opt.as_ref().is_none_or(|v| v.is_empty()) {
                                        __errs.add(#f_name, #m);
                                    }
                                });
                            } else {
                                field_checks.push(quote! {
                                    if __val_opt.is_none() {
                                        __errs.add(#f_name, #m);
                                    }
                                });
                            }
                        } else if kind == FieldKind::String {
                            field_checks.push(quote! {
                                if self.#f_ident.trim().is_empty() {
                                    __errs.add(#f_name, #m);
                                }
                            });
                        } else if kind == FieldKind::Vec {
                            field_checks.push(quote! {
                                if self.#f_ident.is_empty() {
                                    __errs.add(#f_name, #m);
                                }
                            });
                        }
                    }
                    "min" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `min` membutuhkan angka, mis. min:5")
                        })?;
                        match kind {
                            FieldKind::Numeric => {
                                let n: f64 = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `min` harus berupa angka")
                                })?;
                                let m = msg_expr("min_num", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if (*v as f64) < #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            FieldKind::Vec => {
                                let n: usize = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `min` harus berupa angka bulat")
                                })?;
                                let m = msg_expr("min_vec", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if v.len() < #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            _ => {
                                let n: usize = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `min` harus berupa angka bulat")
                                })?;
                                let m = msg_expr("min_str", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        let __s = v.to_string();
                                        if !(#nullable && __s.is_empty()) && __s.chars().count() < #n {
                                            __errs.add(#f_name, #m);
                                        }
                                    }
                                });
                            }
                        }
                    }
                    "max" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `max` membutuhkan angka, mis. max:100")
                        })?;
                        match kind {
                            FieldKind::Numeric => {
                                let n: f64 = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `max` harus berupa angka")
                                })?;
                                let m = msg_expr("max_num", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if (*v as f64) > #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            FieldKind::Vec => {
                                let n: usize = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `max` harus berupa angka bulat")
                                })?;
                                let m = msg_expr("max_vec", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if v.len() > #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            _ => {
                                let n: usize = arg_s.parse().map_err(|_| {
                                    syn::Error::new(spec.span, "argumen `max` harus berupa angka bulat")
                                })?;
                                let m = msg_expr("max_str", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        let __s = v.to_string();
                                        if __s.chars().count() > #n {
                                            __errs.add(#f_name, #m);
                                        }
                                    }
                                });
                            }
                        }
                    }
                    "between" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `between` membutuhkan 2 angka, mis. between:1,10")
                        })?;
                        let (a_s, b_s) = arg_s.split_once(',').ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `between` harus dipisah koma, mis. between:1,10")
                        })?;
                        let a_s = a_s.trim();
                        let b_s = b_s.trim();
                        match kind {
                            FieldKind::Numeric => {
                                let a: f64 = a_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka"))?;
                                let b: f64 = b_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka"))?;
                                let m = msg_expr("between_num", Some(a_s), Some(b_s));
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        let n = *v as f64;
                                        if n < #a || n > #b { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            FieldKind::Vec => {
                                let a: usize = a_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka bulat"))?;
                                let b: usize = b_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka bulat"))?;
                                let m = msg_expr("between_vec", Some(a_s), Some(b_s));
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if v.len() < #a || v.len() > #b { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            _ => {
                                let a: usize = a_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka bulat"))?;
                                let b: usize = b_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `between` harus angka bulat"))?;
                                let m = msg_expr("between_str", Some(a_s), Some(b_s));
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        let len = v.to_string().chars().count();
                                        if len < #a || len > #b { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                        }
                    }
                    "size" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `size` membutuhkan angka")
                        })?;
                        match kind {
                            FieldKind::Vec => {
                                let n: usize = arg_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `size` harus angka bulat"))?;
                                let m = msg_expr("size_vec", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if v.len() != #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                            _ => {
                                let n: usize = arg_s.parse().map_err(|_| syn::Error::new(spec.span, "argumen `size` harus angka bulat"))?;
                                let m = msg_expr("size_str", Some(arg_s), None);
                                field_checks.push(quote! {
                                    if let ::core::option::Option::Some(v) = __val_opt {
                                        if v.to_string().chars().count() != #n { __errs.add(#f_name, #m); }
                                    }
                                });
                            }
                        }
                    }
                    "email" | "url" | "uuid" | "ip" | "json" | "date" | "alpha" | "alpha_num"
                    | "nik" | "npwp" | "phone_id" => {
                        let fn_ident = quote::format_ident!("check_{}", rule_name);
                        let m = msg_expr(rule_name, None, None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !::pakem::__private::#fn_ident(&__s) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "date_format" => {
                        let fmt_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `date_format` membutuhkan format, mis. date_format:Y-m-d")
                        })?;
                        let m = msg_expr("date_format", Some(fmt_s), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !::pakem::__private::check_date_format(&__s, #fmt_s) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "digits" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `digits` membutuhkan jumlah digit, mis. digits:6")
                        })?;
                        let n: usize = arg_s.parse().map_err(|_| {
                            syn::Error::new(spec.span, "argumen `digits` harus berupa angka bulat")
                        })?;
                        let m = msg_expr("digits", Some(arg_s), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !::pakem::__private::check_digits(&__s, #n) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "starts_with" => {
                        let prefix = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `starts_with` membutuhkan awalan")
                        })?;
                        let m = msg_expr("starts_with", Some(prefix), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !__s.starts_with(#prefix) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "ends_with" => {
                        let suffix = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `ends_with` membutuhkan akhiran")
                        })?;
                        let m = msg_expr("ends_with", Some(suffix), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !__s.ends_with(#suffix) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "in" => {
                        let list_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `in` membutuhkan daftar nilai, mis. in:a,b")
                        })?;
                        let items: Vec<&str> = list_s.split(',').map(str::trim).collect();
                        let m = msg_expr("in", Some(list_s), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && ![#(#items),*].contains(&__s.as_str()) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "not_in" => {
                        let list_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `not_in` membutuhkan daftar nilai")
                        })?;
                        let items: Vec<&str> = list_s.split(',').map(str::trim).collect();
                        let m = msg_expr("not_in", Some(list_s), None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if [#(#items),*].contains(&__s.as_str()) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "regex" => {
                        let pat = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `regex` membutuhkan pola, mis. regex:^[a-z]+$")
                        })?;
                        if let Err(e) = regex::Regex::new(pat) {
                            return Err(syn::Error::new(
                                spec.span,
                                format!("pola regex '{}' tidak valid: {}", pat, e),
                            ));
                        }
                        let m = msg_expr("regex", None, None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) && !::pakem::__private::check_regex(&__s, #pat) {
                                    __errs.add(#f_name, #m);
                                }
                            }
                        });
                    }
                    "confirmed" => {
                        let conf_name = format!("{}_confirmation", f_name);
                        if !field_names.contains(&conf_name) {
                            return Err(syn::Error::new(
                                spec.span,
                                format!("aturan `confirmed` memerlukan field `{}` pada struct", conf_name),
                            ));
                        }
                        let conf_ident = quote::format_ident!("{}", conf_name);
                        let m = msg_expr("confirmed", None, None);
                        field_checks.push(quote! {
                            if self.#f_ident != self.#conf_ident {
                                __errs.add(#f_name, #m);
                            }
                        });
                    }
                    "same" | "different" | "before" | "after" => {
                        let other_name = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, format!("aturan `{}` membutuhkan nama field pembanding", rule_name))
                        })?;
                        if !field_names.contains(other_name) {
                            return Err(syn::Error::new(
                                spec.span,
                                format!("aturan `{}` merujuk field '{}' yang tidak ada pada struct", rule_name, other_name),
                            ));
                        }
                        let other_ident = quote::format_ident!("{}", other_name);
                        let m = msg_expr(rule_name, Some(other_name), None);
                        match rule_name {
                            "same" => field_checks.push(quote! {
                                if self.#f_ident.to_string() != self.#other_ident.to_string() {
                                    __errs.add(#f_name, #m);
                                }
                            }),
                            "different" => field_checks.push(quote! {
                                if self.#f_ident.to_string() == self.#other_ident.to_string() {
                                    __errs.add(#f_name, #m);
                                }
                            }),
                            "before" => field_checks.push(quote! {
                                if self.#f_ident.to_string() >= self.#other_ident.to_string() {
                                    __errs.add(#f_name, #m);
                                }
                            }),
                            "after" => field_checks.push(quote! {
                                if self.#f_ident.to_string() <= self.#other_ident.to_string() {
                                    __errs.add(#f_name, #m);
                                }
                            }),
                            _ => {}
                        }
                    }
                    "unique" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `unique` membutuhkan `tabel,kolom`")
                        })?;
                        let segs: Vec<&str> = arg_s.split(',').map(str::trim).collect();
                        if segs.len() < 2 {
                            return Err(syn::Error::new(
                                spec.span,
                                "aturan `unique` minimal membutuhkan `tabel,kolom`",
                            ));
                        }
                        let table = segs[0];
                        let col = segs[1];
                        crate::validate_sql_ident(table, spec.span, "tabel")?;
                        crate::validate_sql_ident(col, spec.span, "kolom")?;
                        let with_trashed = segs.contains(&"withTrashed");
                        let ignore_expr = match segs.get(2).copied().filter(|s| !s.is_empty() && *s != "withTrashed") {
                            Some(ign) => {
                                if let Some(inner) = ign.strip_prefix("{self.").and_then(|s| s.strip_suffix('}')) {
                                    if !field_names.contains(inner) {
                                        return Err(syn::Error::new(
                                            spec.span,
                                            format!("`{}` merujuk field '{}' yang tidak ada pada struct", ign, inner),
                                        ));
                                    }
                                    let ign_ident = quote::format_ident!("{}", inner);
                                    let (_, ign_opt) = field_types.get(inner).copied().unwrap_or((FieldKind::Other, false));
                                    if ign_opt {
                                        quote!(self.#ign_ident.as_ref().map(|x| x.to_string()))
                                    } else {
                                        quote!(::core::option::Option::Some(self.#ign_ident.to_string()))
                                    }
                                } else {
                                    quote!(::core::option::Option::Some(#ign.to_string()))
                                }
                            }
                            None => quote!(::core::option::Option::<::std::string::String>::None),
                        };
                        let m = msg_expr("unique", None, None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) {
                                    let __ign = #ignore_expr;
                                    match ::pakem::__private::check_unique(#table, #col, &__s, __ign.as_deref(), #with_trashed).await {
                                        ::core::result::Result::Ok(true) => {}
                                        ::core::result::Result::Ok(false) => __errs.add(#f_name, #m),
                                        ::core::result::Result::Err(_) => __errs.add(#f_name, #m),
                                    }
                                }
                            }
                        });
                    }
                    "exists" => {
                        let arg_s = rule_arg.ok_or_else(|| {
                            syn::Error::new(spec.span, "aturan `exists` membutuhkan `tabel,kolom`")
                        })?;
                        let segs: Vec<&str> = arg_s.split(',').map(str::trim).collect();
                        if segs.len() < 2 {
                            return Err(syn::Error::new(
                                spec.span,
                                "aturan `exists` minimal membutuhkan `tabel,kolom`",
                            ));
                        }
                        let table = segs[0];
                        let col = segs[1];
                        crate::validate_sql_ident(table, spec.span, "tabel")?;
                        crate::validate_sql_ident(col, spec.span, "kolom")?;
                        let with_trashed = segs.contains(&"withTrashed");
                        let m = msg_expr("exists", None, None);
                        field_checks.push(quote! {
                            if let ::core::option::Option::Some(v) = __val_opt {
                                let __s = v.to_string();
                                if !(#nullable && __s.trim().is_empty()) {
                                    match ::pakem::__private::check_exists(#table, #col, &__s, #with_trashed).await {
                                        ::core::result::Result::Ok(true) => {}
                                        ::core::result::Result::Ok(false) => __errs.add(#f_name, #m),
                                        ::core::result::Result::Err(_) => __errs.add(#f_name, #m),
                                    }
                                }
                            }
                        });
                    }
                    _ => {}
                }
            }

            let val_binding = if is_opt {
                quote!(let __val_opt = self.#f_ident.as_ref();)
            } else {
                quote!(let __val_opt = ::core::option::Option::Some(&self.#f_ident);)
            };

            checks.push(quote! {
                {
                    #attr_expr
                    #val_binding
                    #(#field_checks)*
                }
            });
        }
    }

    let name = &input_struct.ident;
    let auth_check = if struct_perms.is_empty() {
        quote!()
    } else {
        quote! {
            ::pakem::__private::authorize(ctx, &[#(#struct_perms),*]).await?;
        }
    };

    let extract_stmt = if upload_fields.is_empty() {
        quote! {
            let payload = ::pakem::__private::extract_request_body::<Self>(ctx).await?;
        }
    } else {
        let mut limit_inserts = Vec::new();
        let mut field_inits = Vec::new();
        for (u_ident, u_opt, u_max_kb) in &upload_fields {
            let u_name = u_ident.to_string();
            if let Some(kb) = u_max_kb {
                limit_inserts.push(quote! {
                    __limits.insert(#u_name.to_string(), #kb);
                });
            }
            if *u_opt {
                field_inits.push(quote! {
                    #u_ident: __mp.files.remove(#u_name),
                });
            } else {
                field_inits.push(quote! {
                    #u_ident: __mp.files.remove(#u_name).ok_or_else(|| {
                        let mut __e = ::std::collections::HashMap::new();
                        __e.insert(#u_name.to_string(), format!("Berkas '{}' wajib diunggah.", #u_name));
                        ::pakem::__private::AppError::ValidationFields {
                            message: "Validasi berkas gagal.".to_string(),
                            errors: __e,
                        }
                    })?,
                });
            }
        }
        for (t_ident, _t_ty, t_opt) in &text_fields {
            let t_name = t_ident.to_string();
            if *t_opt {
                field_inits.push(quote! {
                    #t_ident: __mp.fields.get(#t_name).and_then(|s| {
                        let tr = s.trim();
                        if tr.is_empty() { None } else { tr.parse().ok() }
                    }),
                });
            } else {
                field_inits.push(quote! {
                    #t_ident: __mp.fields.get(#t_name).cloned().unwrap_or_default().parse().unwrap_or_default(),
                });
            }
        }
        quote! {
            let mut __limits = ::std::collections::HashMap::<String, u64>::new();
            #(#limit_inserts)*
            let mut __mp = ::pakem::__private::parse_multipart_from_ctx(ctx, &__limits).await?;
            let payload = Self {
                #(#field_inits)*
            };
        }
    };

    let store_image_impl = if let Some((first_u, is_opt_u, _)) = upload_fields.first() {
        if *is_opt_u {
            quote! {
                impl #name {
                    /// Simpan gambar yang diunggah secara atomik ke `<storage_root>/<prefix>/<uuidv7>.<ext>`.
                    pub async fn store_image(&self, prefix: &str) -> ::core::result::Result<::core::option::Option<String>, ::pakem::__private::AppError> {
                        match self.#first_u {
                            ::core::option::Option::Some(ref u) => ::core::result::Result::Ok(::core::option::Option::Some(u.store_image(prefix).await?)),
                            ::core::option::Option::None => ::core::result::Result::Ok(::core::option::Option::None),
                        }
                    }
                }
            }
        } else {
            quote! {
                impl #name {
                    /// Simpan gambar yang diunggah secara atomik ke `<storage_root>/<prefix>/<uuidv7>.<ext>`.
                    pub async fn store_image(&self, prefix: &str) -> ::core::result::Result<String, ::pakem::__private::AppError> {
                        self.#first_u.store_image(prefix).await
                    }
                }
            }
        }
    } else {
        quote!()
    };

    let into_model_impl = if let Some(ref model_ty) = req_args.model {
        let model_name_str = quote!(#model_ty).to_string();
        let snake = model_name_str
            .rsplit("::")
            .next()
            .unwrap_or("model")
            .trim()
            .to_lowercase();
        let fn_ident = quote::format_ident!("into_{}", snake);
        let assign_fields: Vec<_> = text_fields
            .iter()
            .map(|(id, _, _)| quote!(#id: self.#id))
            .collect();
        if req_args.publishable {
            quote! {
                impl #name {
                    /// Konversi request menjadi model target dengan resolusi `published_at` murni.
                    pub fn #fn_ident(
                        self,
                        action_type: &str,
                        input_date: ::core::option::Option<chrono::NaiveDate>,
                        today: chrono::NaiveDate,
                    ) -> ::core::result::Result<#model_ty, ::pakem::__private::AppError> {
                        let resolved = ::pakem::helpers::resolve_publish_date(action_type, input_date, today)?;
                        ::core::result::Result::Ok(#model_ty {
                            #(#assign_fields,)*
                            published_at: resolved.map(|d| d.format("%Y-%m-%d").to_string()),
                            ..::core::default::Default::default()
                        })
                    }
                }
            }
        } else {
            quote! {
                impl #name {
                    /// Konversi request menjadi model target.
                    pub fn #fn_ident(self) -> #model_ty {
                        #model_ty {
                            #(#assign_fields,)*
                            ..::core::default::Default::default()
                        }
                    }
                }
            }
        }
    } else {
        quote!()
    };

    #[cfg(feature = "manifest")]
    let manifest_submit = {
        let model_opt = match req_args.model {
            Some(ref model_ty) => {
                let model_name_str = quote!(#model_ty).to_string();
                let clean = model_name_str.replace(' ', "");
                quote!(::core::option::Option::Some(#clean))
            }
            None => quote!(::core::option::Option::None),
        };
        quote! {
            ::pakem::__private::inventory::submit! {
                ::pakem::__private::ManifestEntry::Request {
                    type_name: stringify!(#name),
                    model: #model_opt,
                    fields: &[#(#manifest_fields),*],
                }
            }
        }
    };
    #[cfg(not(feature = "manifest"))]
    let manifest_submit = quote!();

    Ok(quote! {
        #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
        #input_struct

        #store_image_impl
        #into_model_impl
        #manifest_submit

        #[automatically_derived]
        impl ::pakem::__private::Rules for #name {
            async fn validate(&self) -> ::core::result::Result<(), ::pakem::__private::RequestValidationErrors> {
                let mut __errs = ::pakem::__private::RequestValidationErrors::new();
                #(#checks)*
                if __errs.is_empty() {
                    ::core::result::Result::Ok(())
                } else {
                    ::core::result::Result::Err(__errs)
                }
            }
        }

        #[automatically_derived]
        impl ::pakem::__private::FromContext for #name {
            async fn from_context(ctx: &::pakem::__private::Ctx) -> ::core::result::Result<Self, ::pakem::__private::AppError> {
                #auth_check
                #extract_stmt
                if let ::core::result::Result::Err(bag) = <Self as ::pakem::__private::Rules>::validate(&payload).await {
                    return ::core::result::Result::Err(
                        ::pakem::__private::validation_failure_error(ctx, bag, &payload).await
                    );
                }
                ::core::result::Result::Ok(payload)
            }
        }
    })
}

#[cfg(feature = "manifest")]
fn manifest_input_type_tokens(ty: &Type) -> TokenStream2 {
    if let Type::Path(tp) = ty {
        if let Some(seg) = tp.path.segments.last() {
            if seg.ident == "Option" {
                if let syn::PathArguments::AngleBracketed(ref args) = seg.arguments {
                    if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
                        return manifest_input_type_tokens(inner);
                    }
                }
            }
            let ident_str = seg.ident.to_string();
            return match ident_str.as_str() {
                "String" | "str" => quote!(::pakem::__private::InputType::Str),
                "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32"
                | "u64" | "u128" | "usize" => quote!(::pakem::__private::InputType::Int),
                "f32" | "f64" => quote!(::pakem::__private::InputType::Float),
                "bool" => quote!(::pakem::__private::InputType::Bool),
                "NaiveDate" | "NaiveDateTime" | "DateTime" => {
                    quote!(::pakem::__private::InputType::Date)
                }
                "Vec" => quote!(::pakem::__private::InputType::List),
                "HashMap" | "BTreeMap" => quote!(::pakem::__private::InputType::Map),
                _ => quote!(::pakem::__private::InputType::Str),
            };
        }
    }
    quote!(::pakem::__private::InputType::Str)
}

#[cfg(test)]
mod tests {
    use super::expand_request;
    use quote::quote;

    #[test]
    fn wp4_compile_time_rule_errors_and_suggestions() {
        let err_typo = expand_request(
            quote!(),
            quote!(pub struct F { #[rules("requird")] pub title: String }),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err_typo.contains("tidak dikenal") && err_typo.contains("required"),
            "Unexpected typo error: {err_typo}"
        );

        let err_regex = expand_request(
            quote!(),
            quote!(pub struct F { #[rules("regex:[unclosed")] pub code: String }),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err_regex.contains("pola regex") && err_regex.contains("tidak valid"),
            "Unexpected regex error: {err_regex}"
        );

        let err_self = expand_request(
            quote!(),
            quote!(pub struct F { #[rules("unique:users,email,{self.missing_id}")] pub email: String }),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err_self.contains("missing_id"),
            "Unexpected self-field error: {err_self}"
        );
    }
}
