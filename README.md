# GlassPulse v2.0 Pro

Fast, local-first **Glass ERP, 2D Guillotine Sheet Cutting Optimizer, Warehouse/Rack Manager (WMS), Billing & Automation** desktop app built with **Rust + Tauri v2 (Windows WebView2)**.

Designed for **zero GPU/driver crashes** on standard Windows 10/11 PCs, crisp **Indian Devanagari (`Noto Sans Devanagari`) + `Inter`** offline typography, **Warm Cream / Deep Charcoal** themes, a single cohesive green accent, and **100% local SQLite privacy**.

---

## Download `GlassPulse.exe` (Zero Manual Build Setup)

1. Open the **Releases** tab on GitHub.
2. Download either:
   - **`GlassPulse.exe`** (or **`GlassPulse-Portable.zip`**) — runs directly without installation.
   - **`GlassPulse-Setup.exe`** — clean Windows installer with Start Menu & Desktop shortcuts.
3. Double-click to launch! *(No Rust, Python, or Node.js required on your PC.)*

> Trigger a fresh build anytime from **Actions → Build & Release GlassPulse (Windows EXE) → Run workflow**, or by pushing a tag such as `v2.0.1`.

---

## Project Layout

- `crates/glasspulse-core/` — Pure Rust core engine: SQLite WAL (22 Nitomation legacy tables + WMS Racks, Remnants, Cut Plans, Breakage/Remake Queue, Rate Cards, Quotations), strict zero-mismatch Glass Catalog & Matcher, unit/suth/slab/GST billing engine, non-locking Excel/PDF parsers, 2-stage & 3-stage 2D Guillotine Optimizer, QR sticker generator, legacy DB migrator, and updater validator.
- `src-tauri/` — Tauri v2 desktop shell, system tray, custom `GlassPulse` icons, IPC commands, and GitHub Releases auto-updater.
- `ui/` — React + TypeScript + Vite Warm Minimal UI with bundled offline fonts and scoped liquid glass (Navbar & FABs only).
- `.github/workflows/release.yml` — Automated Windows release pipeline.

---

## Run Core Tests Locally

```bash
cargo test -p glasspulse-core
cd ui && npm ci && npm run build
```
