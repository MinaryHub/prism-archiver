# 앱 등록용 스크린샷 & 스토어 그래픽 / Store Listing Assets

English is the primary set in this folder; Korean versions are in [`ko/`](ko/) with identical filenames.
영어 버전이 기본 폴더에 있고, 한국어 버전은 동일한 구조로 [`ko/`](ko/) 폴더에 포함되어 있습니다.

모든 스크린샷은 실제 PRISM Archiver Flutter 앱과 네이티브 Rust `prism_archiver_ffi` 엔진을 실행해 캡처한 화면으로 제작되었습니다.

| 경로 / Path | 대상 스토어 / Target Store | 해상도 / Size | 수량 |
|---|---|---|---:|
| `app-icon-512.png` | Google Play Console 앱 아이콘 (불투명 RGB) | 512×512 | 1 |
| `play-feature-graphic-1024x500.png` / `ko/play-feature-graphic-1024x500.png` | Google Play 그래픽 이미지 (Feature Graphic) | 1024×500 | 2 |
| `android-phone-1080x1920/` · `ko/android-phone-1080x1920/` | Google Play 스마트폰 스크린샷 (9:16) | 1080×1920 | 12 |
| `android-tablet-1920x1200/` · `ko/android-tablet-1920x1200/` | Google Play 10인치 태블릿 스크린샷 (16:10) | 1920×1200 | 12 |
| `desktop-1920x1080/` · `ko/desktop-1920x1080/` | Microsoft Store, Linux (Flathub / Snap Store) | 1920×1080 | 12 |
| `desktop-2880x1800/` · `ko/desktop-2880x1800/` | 고해상도 데스크톱 / Mac App Store (16:10) | 2880×1800 | 12 |

## 스크린샷 구성 (Shots 01–06)

1. `01-create-archive.png` — `.prism` 솔리드 압축 + AES-256-GCM 암호화 생성 및 압축률 리포트
2. `02-browse-extract.png` — 아카이브 목록 탐색, 무결성 검증(CRC32 + 64-bit 해시), 선택/전체 풀기
3. `03-block-inspector.png` — PRISM 블록 텔레메트리 인스펙터 (ASTD 구조 변환, CM-ARC/LZ-rANS, BPB)
4. `04-benchmark-lab.png` — PRISM `-1 / -3 / -9` vs 표준 ZIP 실시간 성능 비교
5. `05-version-autoupdate.png` — 버전관리, 변경 이력, SHA-256 검증 자동 업데이터
6. `06-light-theme.png` — 알라바스터 라이트(Alabaster Light) 미니멀 테마 워크스페이스

## 재생성 방법 / Regenerate

```bash
flutter build linux --release
cp native/target/release/libprism_archiver_ffi.so build/linux/x64/release/bundle/lib/
xvfb-run -a -s "-screen 0 1600x1000x24" \
  ./build/linux/x64/release/bundle/prism_archiver --capture-screenshots /tmp/prism_raw_shots
python3 scripts/generate_store_screenshots.py /tmp/prism_raw_shots
```
