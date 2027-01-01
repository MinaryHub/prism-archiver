# Changelog

All notable changes to **PRISM Archiver (`PRISM 압축`)** are documented in this file.

## [1.2.0] - 2027-01-01
### Changed
- **Minimalist & Sleek UI Redesign (`UI 전면 개편`)**:
  - Introduced the **Obsidian Dark & Alabaster Light** design system (`lib/ui/prism_theme.dart`) with 1-click theme switching in the top bar.
  - Replaced the heavy left `NavigationRail` and stacked Material cards with a slim `56px` top bar, floating segmented pill navigation, centered `840px` workspace, and slim `58px` mobile dock.
  - Streamlined Create, Browse/Extract, PRISM Block Inspector, Benchmark Lab, and Version Manager modals with tabular numeric alignment, concise KO/EN copy, and zero awkward mobile line breaks.
  - Regenerated all 40 EN/KO store screenshots and Google Play Feature Graphics (`1024×500`) showcasing the new UI.

## [1.1.0] - 2027-01-01
### Added
- **End-to-End Version Management & Cross-Platform Auto-Updater (`버전관리`)**:
  - Single-source-of-truth `VERSION` file & `scripts/bump_version.py` CLI bumper + CI version/tag consistency guard.
  - In-app **Version & Update Manager** (`v1.1.0` badge in AppBar) checking GitHub Releases (`MinaryHub/prism-archiver`), matching OS installers (`.exe`/`.zip` on Windows, `.deb`/`.AppImage`/`.tar.gz` on Linux, `.apk` on Android), verifying `SHA256SUMS.txt` digests, and triggering in-place installation.
  - Android native `PackageInstaller` Session API + signing certificate compatibility check + `FileProvider` fallback in `MainActivity.kt`.
  - Google Play Store `.aab` (`PRISM-Archiver-1.1.0-android-playstore.aab`) automated CI build signed with a permanent release keystore.
- **Vector Master Brand & Multi-OS Icon Suite (`아이콘 제작`)**:
  - Master SVGs (`logo/mark.svg`, `mark-playstore.svg`, `mark-foreground.svg`, `logo-dark/light.svg`) + high-res PNGs (`logo/png/`).
  - Android Adaptive Icons (`mipmap-anydpi-v26` + foreground/background/round mipmaps), multi-size Windows `.ico` (`16`–`256` px), Linux hicolor multi-size PNG + scalable SVG, and Google Play `512×512` opaque PNG (`screenshots/app-icon-512.png`).
- **App Store Listing Screenshots & Feature Graphics (`앱등록용 스크린샷`)**:
  - Real Flutter + Rust FFI captures in English & Korean across Desktop (`1920×1080`, `2880×1800`), Android Phone (`1080×1920`), Android Tablet (`1920×1200`), Google Play Feature Graphics (`1024×500`), and store metadata copy (`docs/STORE_LISTING_KO_EN.md`).

## [1.0.0] - 2027-01-01
### Added
- Initial cross-platform release of **PRISM Archiver (`PRISM 압축`)** powered by `MinaryHub/PRISM` (`prism-codec v1.1.0`).
- Multi-file & folder `.prism` (`PRMA` v1) container supporting Solid & Independent modes and **AES-256-GCM + PBKDF2-HMAC-SHA256 (200,000 iters)** authenticated encryption.
- Single-file `.prsm` (`PRSM` v2) stream 100% compatible with `MinaryHub/PRISM` SDK & CLI, plus standard `.zip` compression, browsing, selective extraction, and CRC32 verification.
- Cross-platform Flutter GUI (Create, Browse/Extract, PRISM Block Inspector, Live Benchmark Lab) and standalone `prism-archiver-cli` for Windows, Linux, and Android.
