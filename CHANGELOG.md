# 📝 Changelog — `pakem-macros`

Semua perubahan penting pada procedural macro suite **Pakem Macros** (`pakem-macros`) didokumentasikan di dalam berkas ini.

Format pencatatan mengacu pada [Keep a Changelog](https://keepachangelog.com/en/1.0.0/) dan mengikuti standar [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [1.7.0] - 2026-12-29

### ✨ `#[derive(PakemFields)]` & Penyelarasan Identitas Mandiri
- **Zero-Closure Field Pointers (`src/fields.rs`, `src/lib.rs`)**:
  - Menambahkan `#[derive(PakemFields)]` yang menghasilkan struct pendamping `{Name}Fields` berisi konstanta zero-cost `::pakem::support::Field<Name, FieldTy>` dengan visibilitas field yang dipertahankan, `#[allow(non_upper_case_globals)]`, serta error compile-time yang jelas untuk generic struct, enum, dan tuple/unit struct.
- **Identitas Mandiri (`Cargo.toml`, `README.md`, `src/lib.rs`)**:
  - Membersihkan metadata dan komentar doc proc-macro ke terminologi mandiri Pakem.

---

## [1.6.0] - 2026-12-21

### ✨ Feature `manifest` — Zero-Alloc `ManifestEntry` Emission
- **Feature `manifest` (`Cargo.toml`, `src/controller.rs`, `src/request.rs`, `src/view_composer.rs`)**:
  - Menambahkan feature opt-in `manifest` agar `#[controller]`, `#[request]`, dan `#[view_composer]` mengirimkan deskriptor `'static` bebas alokasi heap (`ManifestEntry::Route`, `ManifestEntry::Request`, `ManifestEntry::Slot`) ke `inventory` untuk dibaca `pakem::manifest::build_manifest()`.

---

## [1.5.0] - 2026-12-19

### ✨ Phase 10b — `strict-auth`, `#[public]`, `#[view_composer]`, `Upload` Request & Ambient `Tx`
- **Opt-In Compile-Time Auth (`strict-auth`, `#[public]`, `src/controller.rs`)**:
  - Menambahkan feature `strict-auth` dan marker `#[public]`: saat aktif, setiap handler mutasi (`#[post]`, `#[put]`, `#[patch]`, `#[delete]`) di dalam `#[controller]` wajib memiliki `#[authorize(...)]`, `#[can(...)]`, atau `#[public]` (compile error yang menyebut nama controller & metode jika terlewat).
  - Mendokumentasikan batas *Single Source of Truth* antara `#[controller]` RBAC dan `#[request]` policy kepemilikan.
- **Macro `#[view_composer]` (`src/view_composer.rs`)**:
  - Menambahkan attribute macro tipis untuk registrasi view composer berbasis `inventory` dengan dukungan `as = "..."`, `cache_secs = N`, dan `cache_key = "..."`.
- **Integrasi `#[request]` untuk `Upload` & Model (`src/request.rs`)**:
  - Mengenali field `Upload` / `Option<Upload>` (`max_kb`, delegasi ke `parse_multipart_from_ctx`, serta helper `store_image`), rule `image`/`max_kb`/`mimes`, dan opsi `#[request(model = ..., publishable)]` yang meng-generate `into_<model>`.
- **Routing Transaksi Ambient di `PakemModel` (`src/lib.rs`)**:
  - `Model::find`, `Model::save`, dan `Model::delete` otomatis melewati `current_tx()` ketika transaksi ambient aktif.

---

## [1.4.0] - 2026-12-12

### ✨ Phase 9 — Clean Controller, Request Rules, Filter, Service & Middleware Macros
- **Controller & Route Macros (`#[controller]`, `#[get]`, `#[post]`, `#[put]`, `#[delete]`, `#[patch]`)**:
  - Menghasilkan handler Axum dengan extractor tunggal `Ctx`, auto-discovery `inventory`, serta pembungkusan ekspresi akhir ke `IntoReply` tanpa boilerplate `req: Request` maupun `PakemResult`.
  - Mendukung route-model binding lewat parameter (mis. `post: Post` untuk `{post}`), `#[authorize("izin")]` sebelum query binding (HTTP 403), dan `#[can("aksi", param)]` setelah binding.
- **Validasi Deklaratif (`#[request]` & `#[rules("...")]`)**:
  - Mendukung aturan gaya Laravel (`required`, `nullable`, `min`, `max`, `email`, `url`, `confirmed`, `in:...`, serta aturan async `unique:tabel,kolom` dan `exists:tabel,kolom`) dengan pesan berbahasa Indonesia.
- **Filter Query & Resource (`#[filter]` & `#[derive(Resource)]`)**:
  - Parsing query URL aman berbasis daftar putih kolom (`eq`, `like`, `between`, `sort`) dan serialisasi resource.
- **Service, Repository, Transaksi & Audit (`#[service]`, `#[repository]`, `#[transactional]`, `#[audit]`)**:
  - Mendukung eksekusi komponen stateless dengan konteks ambient, transaksi otomatis (commit/rollback/savepoint), dan jejak audit.
- **Middleware & Provider (`#[middleware]`, `#[provider]`)**:
  - Mendukung middleware dan boot provider sebagai fungsi `async fn` biasa.
- **Pesan Error Ramah Pengguna**:
  - Seluruh pelanggaran kontrak macro mengeluarkan `syn::Error::new_spanned` berbahasa Indonesia dan diuji dengan `trybuild` serta `macrotest`.

---

## [1.3.3] - 2026-12-12

### 🐛 Perbaikan Kompilasi `--all-features` (`pg-fast` & `any-fallback`)
- **`from_tokio_pg_row` (`pg-fast`)**: Memakai `row_decoder::try_get_tokio_pg_field(row, idx)` agar field bertipe `u64`, `NaiveDate`, `NaiveDateTime`, `Decimal`, dan `serde_json::Value` (beserta `Option<...>`) dapat dikompilasi dan didekode di atas `tokio_postgres::Row`.
- **Cabang `any-fallback` pada `save()`**: Memakai `query_with::<sqlx::Any, _>` + `row_decoder::bind_model_fields_to_any` agar model bertipe `NaiveDate`/`Decimal`/`serde_json::Value`/`u64` tidak gagal pada `Encode<Any>` / `Type<Any>` maupun inferensi `MySql` vs `Any`.

---

## [1.3.2] - 2026-12-11

### ✨ Pemetaan Tipe Rust Lengkap & Feature Gate `any-fallback` (Phase 8)
- **Dukungan Tipe Field Lengkap (`#[derive(PakemModel)]`)**:
  - Memetakan `u64`, `u32`, `Decimal`, `NaiveDate`, `NaiveDateTime`, `DateTime<Utc>`, `serde_json::Value` (beserta varian `Option<...>`) ke dekoder lenient per backend (`try_get_*_lenient`) dan helper bind `ToModelBind` pada `save()`.
- **Feature Gate `any-fallback`**:
  - `from_any_row`, `impl FromRow<AnyRow>`, dan fallback `&pool.pool` kini dipagari `#krate::__pakem_if_any_fallback!` sehingga `pakem-orm` tanpa `any-fallback` dapat dikompilasi murni dengan pool native.

---

## [1.3.1] - 2026-12-11

### 🐛 Perbaikan Decoder Native MySQL / PostgreSQL / SQLite (Issue #1)
- **Lenient `from_mysql_row`, `from_pg_row`, & `from_sqlite_row`**:
  - Makro `#[derive(PakemModel)]` kini membangkitkan decoder lenient (`try_get_mysql_*_lenient`, `try_get_pg_*_lenient`, `try_get_sqlite_*_lenient`) berbasis nama kolom untuk `MySqlRow`, `PgRow`, dan `SqliteRow`, sehingga kolom `DATE`, `TIME`, `DATETIME`, `TIMESTAMP`, `BIGINT UNSIGNED`, `DECIMAL`, `BLOB`, dan `NULL` dapat dibaca aman ke `String`, `Option<String>`, `i64`, `f64`, `bool`, atau `Vec<u8>`.

---

## [1.3.0] - 2026-12-11

### ✨ Phase 7: Kolom `#[pakem(lazy)]`, `Option<Vec<u8>>`, & `FromMssqlRow`
- **Kolom Lazy (`#[pakem(lazy)]` / `#[lazy]`)**:
  - Mengecualikan field bertipe berat (mis. `foto: Option<Vec<u8>>`) dari `SELECT_COLUMNS` dan mengekspornya ke `Model::LAZY_COLUMNS` agar query daftar tidak menarik BLOB besar secara bawaan.
- **Dukungan BLOB & Decoder Lenient (`Vec<u8>` / `Option<Vec<u8>>`)**:
  - Cabang dekoder `try_get_bytes_lenient` & `try_get_opt_bytes_lenient` otomatis di-generate pada implementasi `FromRow` untuk `AnyRow`, `SqliteRow`, `PgRow`, dan `MySqlRow`.
- **MSSQL Native Row (`#[cfg(feature = "mssql")] Model::from_mssql_row`)**:
  - Makro `#[derive(PakemModel)]` kini membangkitkan `from_mssql_row(row: &tiberius::Row)` di bawah feature gate `mssql` menggunakan `mssql_adapter::try_row_to_json`.

---

## [1.2.1] - 2026-12-09

### 🛠️ Perbaikan Macro `#[derive(PakemModel)]` (Phase 6 WP1)
- **M1**: Menghapus heuristik nama kolom `information`/`LEFT` pada `select_clause`; memakai decoder lenient `row_decoder`.
- **M2**: Soft delete di `find()` & `all()` memakai `AND deleted_at IS NULL` tanpa menimpa kondisi sebelumnya.
- **M3 & M4**: `save()` mengondisikan `updated_at` hanya bila field ada pada struct dan mendukung insert paralel dengan ID unik.
- **M5**: Quoting identifier kolom/tabel sesuai dialek (`"col"`, `` `col` ``, `[col]`) untuk nama reserved keyword.
- **M6**: Memperbaiki pluralisasi tabel (mis. `Category` -> `categories`).
- **M7**: Memakai `#krate::__private::{async_trait, sqlx}` dan `where_eq` dengan `Into<Value>` serta `FromRow` untuk `SqliteRow`/`PgRow`/`MySqlRow`/`AnyRow`.

---

## [1.2.0] - 2026-12-07

### ✨ `Model::create(pool, data)` di `#[derive(PakemModel)]`
- **Ergonomic Insert Helper**: Menambahkan `pub async fn create(pool: &#krate::database::connection::DatabasePool, mut data: Self) -> Result<Self, sqlx::Error>` pada blok `impl #name` yang menyimpan model via `data.save(pool).await?`, mengisi field primary key secara otomatis (`data.#primary_key_ident = id as _`), dan mengembalikan `Ok(data)`.

---

## [1.1.3] - 2026-12-07

### ✨ `#[derive(PakemModel)]` Kini Meng-generate `FromRow<'r, AnyRow>`
- **Auto-implement `sqlx::FromRow<'r, sqlx::any::AnyRow>`**: `#[derive(PakemModel)]` kini menghasilkan `impl<'r> sqlx::FromRow<'r, sqlx::any::AnyRow> for Model` yang memanggil `Self::from_any_row(row)` (decoder lenient `pakem_orm::database::row_decoder::*`).
- Model cukup memakai `#[derive(Debug, Serialize, Deserialize, Clone, Default, PakemModel)]` tanpa perlu `FromRow` bawaan `sqlx` lagi, sehingga query `sqlx::query_as::<sqlx::Any, Model>` maupun `Model::query(...)` otomatis memakai decoder toleran (`NULL` fallback, `BLOB`→`String`, numerik→`String`).

---

## [1.1.2] - 2026-12-07

### ✨ Lenient `AnyRow` Decoder (`Model::from_any_row`)
- **Generasi `Model::from_any_row()`**: `#[derive(PakemModel)]` kini menghasilkan `fn from_any_row(row: &sqlx::any::AnyRow)` menggunakan `database::row_decoder::*` untuk field `String`, `Option<String>`, `i64`, `Option<i64>`, `i32`, `Option<i32>`, `bool`, `Option<bool>`, `f64`, dan `Option<f64>`, serta mempertahankan dukungan raw identifier (`r#type` → `"type"`).
- **Backward Compatibility**: Tidak men-generate `impl FromRow<'r, AnyRow>` sehingga model dengan `#[derive(FromRow, PakemModel)]` tetap kompilasi tanpa konflik.
- **Fallback `sqlx::Any` di `find()` & `all()`**: Jalur fallback `sqlx::Any` pada `find()` dan `all()` diarahkan ke `Self::from_any_row`.

---

## [1.1.1] - 2026-12-04

### ⚡ Dukungan `i32` Primary Key & `pg-fast` (`tokio-postgres`) Row Decode
- **Primary Key Cast `as i64`**: Memastikan `save()`, `delete()`, `soft_delete()`, `restore()`, `force_delete()`, `has_many()`, `has_one()`, dan `belongs_to_many()` mengonversi `#primary_key_ident as i64` sehingga `PakemModel` mendukung kolom `SERIAL`/`INT4` (`i32`) di PostgreSQL tanpa error tipe.
- **`Model::from_tokio_pg_row()`**: Menambahkan generasi *positional decode* `#[inline]` untuk `tokio_postgres::Row` di balik makro `__pakem_if_pg_fast!`.

---

## [1.1.0] - 2026-12-01

### ⚡ Compile-Time SQL, Typed Columns & Native Execution (`pakem-orm` Ready)
- **Safety & Hygiene (P0 & P5)**:
  - Mengganti `panic!` dan error atribut yang diabaikan (`#[pakem(...)]`, `#[table(...)]`, `#[column(...)]`, `#[rule(...)]`) menjadi `syn::Error` dengan *span* yang akurat.
  - Menambahkan deteksi tipe integer/boolean via AST `syn::Type` (`is_int_or_bool_type`) tanpa stringification.
  - Menghapus fallback `SELECT COALESCE(MAX(pk), 0)` pada `save()` non-Postgres; kini memakai `RETURNING` (PostgreSQL & SQLite) dan `LAST_INSERT_ID()` pada koneksi yang sama (MySQL).
  - Menambahkan `#[pakem(naming = "snake_plural")]`, `#[pakem(crate = "...")]`, `#[automatically_derived]`, dan konstanta `Model::COLUMNS`.
- **Compile-Time SQL & Typed Columns (P1)**:
  - Menghasilkan literal SQL statis per backend (`Postgres`, `MySql`, `Sqlite`, `Mssql`) untuk `find`, `all`, `save`, dan `delete` tanpa `format!` atau `prepare_sql` di *hot path*.
  - Menghasilkan konstanta kolom bertipe `Column<Self, T>` untuk setiap field model.
- **Native Pool & Positional `FromRow` Decode (P2 & P4)**:
  - `find`, `all`, `save`, dan `delete` langsung mengeksekusi via `pg_pool`, `sqlite_pool`, atau `mysql_pool` jika tersedia dengan `#[inline]` positional `Row::try_get(row, idx)`.
- Menetapkan MSRV `rust-version = "1.85"` (Edition 2024).

---

## [1.0.5] - 2026-11-27

### 🐛 Perbaikan Bug & Keandalan Macro
- **Akurasi `Model::delete()` & `destroy()`**: Mengembalikan `Ok(res.rows_affected() > 0)` alih-alih selalu `Ok(true)` saat baris tidak ditemukan.
- **Tanpa Pemotongan Teks (`LEFT(..., 16383)`)**: Menghapus pemotongan otomatis 16.383 karakter pada kolom teks panjang (`content`, `body`, `description`, `message`, dsb.) agar data utuh.

### 🦀 Rust 2024 Edition Compatibility & Package Rename
- **Konsistensi Nama Crate (`pakem-derive`)**: Mengganti nama package crates.io menjadi `pakem-derive` agar seluruh ekosistem konsisten memakai tanda hubung (`-`).
- Migrasi manifest ke Rust 2024 Edition (`edition = "2024"`).
- Pembaruan dependensi `syn` (v2/v3), `quote`, dan `proc-macro2`.
- Dukungan macro derive `PakemModel` untuk integrasi ORM mutakhir.
