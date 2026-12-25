<p align="center">
  <img src="assets/westfy_logo.png" width="104" alt="WESTFY logo">
</p>

<h1 align="center">WESTFY</h1>

<p align="center">
  <strong>Windows-first, ultra-low-RAM native Spotify client written in Rust — DirectX 12 Liquid Glass UI, streaming Ogg/FLAC engine, EQ, Mix, Lyrics &amp; 1-Click Auto-Update.</strong>
</p>

<p align="center">
  <a href="https://github.com/lzoyncode/WESTFY/releases/latest"><strong>Son Sürümü İndir (Windows x64 Setup.exe)</strong></a>
</p>

WESTFY is based on the MIT-licensed open-source [Rustify](https://github.com/Davidonchik/rustify) codebase, customized, rebranded, isolated, and memory-tuned for Windows x64. WESTFY is not affiliated with Spotify AB and does not require the official Spotify desktop client.

## İndirme ve Otomatik Güncelleme (Windows x64)

1. [Releases](https://github.com/lzoyncode/WESTFY/releases/latest) sayfasından **`WESTFY-x.y.z-windows-x86_64-Setup.exe`** dosyasını indirip kurun (tek tıkla `%LOCALAPPDATA%\Programs\WESTFY` altına kurulur).
2. Yeni bir sürüm yayımlandığında WESTFY açılışta ve arka planda **GitHub Releases** (`lzoyncode/WESTFY`) üzerinden kontrol eder:
   - Üst çubukta **`Güncelle · vX.Y.Z`** butonu ve **Ayarlar → WESTFY Hakkında** bölümünde **`Şimdi Güncelle`** butonu otomatik olarak görünür.
   - Butona tıkladığınızda yeni sürüm **SHA-256** doğrulaması ile indirilir, kurulur ve uygulama otomatik yeniden başlatılır.

## Features

- OAuth device-flow login with Windows DPAPI-encrypted session storage
- **%100 Turkish** UI localization alongside 7 other languages
- Home, search, library, playlists, albums, artists, podcasts, and local audio files (MP3/AAC/FLAC/Ogg/WAV)
- Incremental streaming playback (Ogg Vorbis / FLAC) with disk cache, prefetch, queue, shuffle, repeat, and autoplay
- 6-band Basic / 12-band Pro equalizer, presets, auto preamp, limiter, spectrum visualizer, and audio effects (Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb)
- Two switchable interfaces (**Liquid Glass** & **Spotify**) with **8 independent accent/surface color palettes** each
- Beat-matched **Mix** transitions with tempo/key detection and transition editor
- Synced lyrics (Spotify & LRCLIB) with word/line/fill highlighting
- Canvas playback, Windows SMTC media controls, global hotkeys, and system tray
- Discord Rich Presence (WESTFY app ID `1586149807959834818`, `westfy_logo.png` badge, download button & custom Client ID setting) and Spotify Connect (beta)
- Per-user Windows installer (`Setup.exe`), 1-click GitHub Releases auto-updater, isolated single-instance mutex (`Local\WESTFY.Player.v1`), and optional Windows startup entry

## Windows Low-RAM Tuning

- **Thin LTO, single codegen unit, symbol stripping, `panic = "abort"`** release profile in `Cargo.toml`
- **2-thread Tokio async runtime** with **768 KiB** worker stacks (instead of 4 × 2 MiB)
- **`low_power: true`** adapter selection on Windows DX12 so integrated GPUs are preferred over waking discrete GPU drivers
- Tightened `wgpu` suballocation hints in `vendor/rust-glass/src/gpu/mod.rs` (`2 MiB .. 8 MiB`)
- Automatic **`K32EmptyWorkingSet`** working-set trim after startup settle and whenever minimized to the system tray
- Event-driven `rust-glass` rendering (idle window uses minimal CPU/GPU)

## Data & Cache Paths

- App data & DPAPI-encrypted session: `%LOCALAPPDATA%\WESTFY`
- Audio & cover caches: `%LOCALAPPDATA%\WESTFY\cache` (override with `WESTFY_CACHE`)
- Default per-user install path: `%LOCALAPPDATA%\Programs\WESTFY`
- Uninstall registry key: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\WESTFY`

## Build, Test & Release (Windows x64)

```powershell
cargo test --workspace
.\scripts\package-windows.ps1 -SetupOnly
```

Tagging a new version (after bumping `version` in `Cargo.toml`) automatically builds and publishes the Windows `Setup.exe` release via `.github/workflows/release.yml`:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

## License & Attribution

Project code is licensed under [MIT](LICENSE) (preserving copyright of the original `Davidonchik/rustify` contributors alongside WESTFY).
Embedded clean-room PlayPlay resources remain subject to `crates/rustify-core/src/playplay/data/NOTICE.md` (CC BY-NC-SA 4.0, SpotiRip-Lossless).
