# PhyBrowser

Browser multi-akun super ringan dan cepat yang dibangun dengan **Rust** + **Chromium (WebView2)**, terinspirasi dari **Shift** dan **Arc Browser**.

## Fitur Utama

- **Isolasi Akun 100% (Multi-Profile & Per-Tab Isolation)**
  - Setiap Profil/Workspace (*Personal*, *Work*, *Social / WA*, atau profil kustom tak terbatas) memiliki direktori sesi WebView2 terpisah (`%LOCALAPPDATA%\PhyBrowser\profiles\<id>`).
  - Cookie, localStorage, IndexedDB, cache, dan sesi login (Gmail, WhatsApp Web, Instagram, GitHub, dll.) benar-benar terpisah tanpa bentrok.
  - Tombol **🔒 Isolasi (`Ctrl+Shift+T`)** membuka tab instan dengan container/sesi sementara yang terpisah total dan otomatis dibersihkan saat tab ditutup.
- **Password Vault Terenkripsi (AES-256-GCM) + Autofill**
  - Deteksi otomatis form login di halaman web → memunculkan banner **"Simpan password?"** bergaya Chrome.
  - Penyimpanan lokal terenkripsi **AES-256-GCM** (`%LOCALAPPDATA%\PhyBrowser\vault.enc`).
  - **One-Click Autofill** langsung dari omnibox (ikon 🔑 muncul otomatis saat domain cocok) atau dari Password Vault.
  - **Password Generator** bawaan untuk membuat password kuat secara instan.
- **UI/UX Kekinian (Shift + Arc + Raycast)**
  - Profile Rail kiri + Sidebar Tab & Pinned Apps yang bisa disembunyikan (`Ctrl+B`).
  - Warna aksen dinamis mengikuti profil yang sedang aktif.
  - Tema **Dark (Obsidian Glass)** dan **Light (Clean Frost)**.
  - **Command Palette (`Ctrl+K`)** untuk berpindah tab, profil, atau menjalankan aksi secepat kilat.
- **Hemat RAM (Tab Hibernation / Auto-Sleep)**
  - Tidurkan tab secara manual (`💤`) atau otomatis setelah N menit tidak aktif untuk membebaskan proses & RAM WebView2.
- **Fitur Browser Lengkap**
  - Smart Omnibox (URL otomatis & pencarian Google / DuckDuckGo / Bing / Brave Search).
  - Pinned Apps per profil, Bookmarks, Riwayat Browsing, Zoom, DevTools (`F12`), Ad-Blocker ringan, dan Session Restore.

## Cara Menjalankan

```powershell
# Mode development
cargo run

# Build versi release (binary super kecil & cepat)
cargo build --release
.\target\release\phybrowser.exe
```

## Pintasan Keyboard (Shortcuts)

| Shortcut | Fungsi |
| :--- | :--- |
| `Ctrl + T` | Tab baru di profil aktif |
| `Ctrl + Shift + T` | Tab Terisolasi baru (akun berbeda instan) |
| `Ctrl + W` | Tutup tab aktif |
| `Ctrl + L` | Fokus ke Address Bar / Omnibox |
| `Ctrl + K` | Buka Command Palette |
| `Ctrl + B` | Sembunyikan / tampilkan sidebar tab |
| `Ctrl + R` | Muat ulang halaman |
| `F12` | Buka / tutup Developer Tools |
