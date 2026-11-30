# 📝 Changelog — `pakem-macros`

Semua perubahan penting pada procedural macro suite **Pakem Macros** (`pakem-macros`) didokumentasikan di dalam berkas ini.

Format pencatatan mengacu pada [Keep a Changelog](https://keepachangelog.com/en/1.0.0/) dan mengikuti standar [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
