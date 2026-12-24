# 🔮 Pakem Derive (`pakem-derive`)

<p align="center">
  <img src="https://raw.githubusercontent.com/pakem-rs/framework/main/resources/images/logo.svg" alt="Pakem Framework Logo" width="120">
</p>

> **"Pakem Framework — Konvensi Sederhana, Kecepatan Native Rust, Aman untuk Era AI."**  
> _Procedural macros powering Pakem Framework & `pakem-orm` — Model ORM derivation, typed columns, lazy BLOB loading, lenient row decoding, and declarative form validation._

[![Crates.io](https://img.shields.io/crates/v/pakem-derive.svg)](https://crates.io/crates/pakem-derive)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-2024_Edition-orange.svg)](https://www.rust-lang.org)
[![Pakem Framework](https://img.shields.io/badge/ecosystem-Pakem%20Framework-purple.svg)](https://github.com/pakem-rs/framework)

---

## 🌟 Fitur Utama

`pakem-derive` menyediakan makro prosedural (_procedural macros_) yang membebaskan pengembang dari penulisan kode repetitif (_boilerplate_):

1. **`#[derive(PakemModel)]`**:
   - Membangkitkan implementasi trait `Model` secara otomatis beserta fungsi CRUD statis & instance: `find()`, `all()`, `create()`, `save()`, `delete()`, `query()`, `native()`, `paginate()`, `factory()`.
   - Menghasilkan **Typed Column Constants** (`User::ID`, `User::EMAIL`, `Pegawai::KD_PEGAWAI`) untuk compile-time query safety, termasuk `.cast("VARCHAR(50)")`, `.eq(...)`, `.like(...)`, `.asc()`, `.desc()`.
   - Menghasilkan **`FromRow` lenient** untuk `SqliteRow`, `PgRow` (`postgres` & `pg-fast` via `FromTokioPgField`), `MySqlRow` (mendukung penuh `DATE`, `TIME`, `DATETIME`, `TIMESTAMP`, `BIGINT UNSIGNED`, `DECIMAL`), `FromMssqlRow` (fitur `mssql`), serta opt-in `AnyRow` (`any-fallback`) — mendukung tipe `u64`, `u32`, `Decimal`, `NaiveDate`, `NaiveDateTime`, `DateTime<Utc>`, `serde_json::Value`, dan `Vec<u8>` / `Option<Vec<u8>>` (**tanpa** perlu menambahkan `FromRow` di `#[derive(...)]`).
   - Mendukung atribut **`#[pakem(lazy)]`** (atau `#[lazy]`) untuk mengecualikan kolom BLOB/gambar besar dari `SELECT` bawaan (`SELECT_COLUMNS` & `LAZY_COLUMNS`) agar hanya dimuat saat dibutuhkan lewat `.value(Col)` atau `.blob_len(Col)`.
   - Mendukung kustomisasi tabel (`#[pakem(table = "dbo.pegawai", crate = "::pakem_orm")]` atau `#[table("nama_tabel")]`), primary key kustom (`#[primary_key]`), Smart Soft Deletes (`deleted_at: Option<String>`), serta relasi `has_many!`, `has_one!`, `belongs_to!`, `belongs_to_many!`.

2. **`#[pakem_form]`**:
   - Validasi form deklaratif dengan sintaks ekspresif dan ringkas: `#[rule("required|email|min:3|max:50")]`.
   - Mengubah aturan teks secara otomatis menjadi implementasi `validator::Validate` dan error pesan lokal tanpa konfigurasi manual yang berbelit-belit.

3. **Controller, Request, View Composer & Service Macros (`#[controller]`, `#[request]`, `#[view_composer]`, `#[service]`, `#[transactional]`, `#[audit]`, `#[filter]`, `#[derive(Resource)]`)**:
   - Mendukung `strict-auth` + `#[public]` (verifikasi compile-time handler mutasi), `#[view_composer("backend.*", cache_secs = N)]`, `Upload` / `Option<Upload>` di `#[request(model = ..., publishable)]`, dan routing transaksi ambient `current_tx()` otomatis pada `PakemModel`.

---

## 📦 Instalasi

Tambahkan dependensi ke berkas `Cargo.toml` Anda:

```toml
[dependencies]
pakem-derive = "1.6.0"
pakem-orm = "0.7.0"
serde = { version = "1", features = ["derive"] }
```

_(Catatan: Jika Anda menggunakan framework `pakem`, kedua crate di atas sudah diekspor ulang secara otomatis melalui `pakem::prelude::*`.)_

---

## 🚀 Panduan Penggunaan

### 1. Derive Model ORM (`#[derive(PakemModel)]`)

> **Penting:** Jangan sertakan `FromRow` di dalam `#[derive(...)]` karena `#[derive(PakemModel)]` sudah membangkitkan `FromRow` & `FromMssqlRow` versi lenient sendiri (termasuk dukungan `Option<Vec<u8>>` dan nullable fallback).

```rust
use pakem_orm::prelude::*; // atau `use pakem::prelude::*;`
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, Default, PakemModel)]
#[pakem(table = "dbo.pegawai", crate = "::pakem_orm")] // di dalam pakem framework cukup `#[table("dbo.pegawai")]`
pub struct Pegawai {
    #[primary_key]
    pub id: i64,
    pub kd_pegawai: String,
    pub nama: String,
    #[pakem(lazy)]
    pub foto: Option<Vec<u8>>, // Dikecualikan dari SELECT * bawaan
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub deleted_at: Option<String>,
}
```

Contoh penggunaan setelah `PakemModel` didefinisikan:

```rust
// 1. Ambil koleksi ringan (kolom #[pakem(lazy)] tidak ikut di-SELECT)
let list = Pegawai::native(db)
    .where_col(Pegawai::NAMA.like("Budi%"))
    .order_col(Pegawai::ID.desc())
    .limit(20)
    .get()
    .await?;

// 2. Ambil satu kolom BLOB spesifik secara bertipe & aman (dengan CAST bila perlu)
let foto: Option<Vec<u8>> = Pegawai::native(db)
    .where_col(Pegawai::KD_PEGAWAI.cast("VARCHAR(50)").eq("PG-001"))
    .value(Pegawai::FOTO)
    .await?;

// 3. Simpan & paginasi via PakemModel
let created = Pegawai::create(db, Pegawai { kd_pegawai: "PG-002".into(), nama: "Ani".into(), ..Default::default() }).await?;
let page = Pegawai::paginate(db, 1, 15).await?;
```

#### Ringkasan Atribut `PakemModel`

| Atribut | Target | Fungsi |
| --- | --- | --- |
| `#[table("...")]` | Struct | Nama tabel (mendukung `dbo.pegawai` untuk MSSQL) |
| `#[pakem(table = "...", crate = "...")]` | Struct | Konfigurasi tabel dan path crate ORM (mis. `"::pakem_orm"` untuk standalone) |
| `#[primary_key]` | Field | Menandai kolom primary key selain `id` |
| `#[pakem(lazy)]` / `#[lazy]` | Field | Mengecualikan kolom berat (mis. `Option<Vec<u8>>`) dari `SELECT` bawaan |

---

### 2. Validasi Form Deklaratif (`#[pakem_form]`)

Definisikan form input web atau REST API dengan aturan validasi deklaratif:

```rust
use pakem_derive::pakem_form;

#[pakem_form]
pub struct RegisterForm {
    #[rule("required|min:3|max:50")]
    pub name: String,

    #[rule("required|email")]
    pub email: String,

    #[rule("required|min:8")]
    pub password: String,
}
```

Aturan yang didukung:

- `required` — Field wajib diisi dan tidak boleh kosong.
- `email` — Format alamat surel yang valid.
- `url` — Format URL yang valid.
- `min:X` — Panjang karakter minimal `X`.
- `max:X` — Panjang karakter maksimal `X`.

---

## MSRV & Lisensi

Membutuhkan Rust **1.85+** (Edition 2024). Berlisensi **MIT**.
