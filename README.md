<p align="center">
  <img src="logo/png/logo-dark.png" alt="PRISM Archiver" width="620" />
</p>

# PRISM Archiver (`PRISM 압축`) v1.2.0

> 차세대 무손실 데이터 압축 엔진 **[MinaryHub/PRISM](https://github.com/MinaryHub/PRISM)** (`prism-codec v1.1.0`)으로 만든 심플하고 세련된 크로스플랫폼 압축·풀기 프로그램
> **Windows · Linux · Android** 공식 설치파일 & Google Play `.aab` · 다크/라이트 미니멀 UI · `.prism` / `.prsm` / `.zip` · AES-256-GCM 암호화 · 자동 업데이트

<p align="center">
  <img src="screenshots/ko/play-feature-graphic-1024x500.png" alt="PRISM Archiver Feature Graphic" width="760" />
</p>

---

## 주요 기능

1. **다중 파일·폴더 PRISM 아카이브 (`.prism`)**
   - **솔리드(Solid) 모드**: 유사 확장자 파일을 자동 군집화해 PRISM ASTD + CM-ARC 압축률을 극대화
   - **독립(Independent) 모드**: 파일별 독립 `.prsm` 프레임으로 빠른 선택 추출 지원
   - **AES-256-GCM 암호화**: PBKDF2-HMAC-SHA256 (200,000회) 키 파생으로 디렉터리 인덱스와 데이터를 모두 암호화·인증
2. **PRISM 단일 파일 스트림 (`.prsm`) & 표준 ZIP (`.zip`)**
   - `MinaryHub/PRISM` v1.1.0 개발자 SDK(C++, Rust, Java, C#, Python) 및 CLI와 100% 비트 호환
   - 일반 `.zip` 아카이브 생성, 내부 파일 검색, 선택 해제, CRC32 무결성 검증
3. **PRISM 블록 인스펙터 & 실시간 벤치마크**
   - 블록별 구조 변환(`Tabular`, `JsonSkeleton`, `Float32Pred`, `BwtMtf`, `LexDict`, `X86Bcj`), 엔트로피 백엔드(`CM-ARC`, `LZ-rANS`), BPB, CRC32 시각화
   - 내 파일 또는 내장 혼합 코퍼스로 `PRISM -1 / -3 / -9` vs `ZIP (Deflate)` 실시간 비교
4. **버전관리 및 SHA-256 자동 업데이트 (`v1.1.0+`)**
   - 상단 `v1.2.0` 배지에서 GitHub Releases 최신 버전 확인, OS 맞춤 설치파일 자동 매칭, `SHA256SUMS.txt` 무결성 검증 및 원클릭 업데이트
   - Android 네이티브 `PackageInstaller` 세션 API 기반 앱 내 APK 업데이트 지원
   - 단일 진실 원천(SSOT) 버전 관리: `python3 scripts/bump_version.py <X.Y.Z>` & CI 태그 일관성 검증

---

## 화면 미리보기 (Screenshots — Dark & Light UI)

### 데스크톱 (`1920×1080` · Windows / Linux)

| 압축하기 (Obsidian Dark) | 아카이브 탐색 · 풀기 |
|---|---|
| ![압축하기](screenshots/ko/desktop-1920x1080/01-create-archive.png) | ![풀기](screenshots/ko/desktop-1920x1080/02-browse-extract.png) |

| PRISM 블록 인스펙터 | PRISM vs ZIP 실시간 벤치마크 |
|---|---|
| ![인스펙터](screenshots/ko/desktop-1920x1080/03-block-inspector.png) | ![벤치마크](screenshots/ko/desktop-1920x1080/04-benchmark-lab.png) |

| 버전관리 · SHA-256 자동 업데이트 | 알라바스터 라이트 테마 (Alabaster Light) |
|---|---|
| ![버전관리](screenshots/ko/desktop-1920x1080/05-version-autoupdate.png) | ![라이트 테마](screenshots/ko/desktop-1920x1080/06-light-theme.png) |

### Android 스마트폰 (`1080×1920` · Google Play)

| 압축 (Dark) | 풀기 · 무결성 검증 | 실시간 벤치마크 | 라이트 테마 (Light) |
|---|---|---|---|
| ![모바일 압축](screenshots/ko/android-phone-1080x1920/01-create-archive.png) | ![모바일 풀기](screenshots/ko/android-phone-1080x1920/02-browse-extract.png) | ![모바일 벤치마크](screenshots/ko/android-phone-1080x1920/04-benchmark-lab.png) | ![모바일 라이트](screenshots/ko/android-phone-1080x1920/06-light-theme.png) |

---

## 설치파일 다운로드 ([GitHub Releases](https://github.com/MinaryHub/prism-archiver/releases))

| 플랫폼 | 설치파일 | 설치 방법 |
|---|---|---|
| **Windows (x64 설치형)** | `PRISM-Archiver-1.2.0-windows-x64-setup.exe` | 설치 마법사 실행 (`.prism`/`.prsm` 파일 연결 지원) |
| **Windows (포터블)** | `PRISM-Archiver-1.2.0-windows-x64-portable.zip` | 압축 해제 후 `prism_archiver.exe` 실행 |
| **Linux (Debian/Ubuntu)** | `PRISM-Archiver-1.2.0-linux-amd64.deb` | `sudo apt install ./PRISM-Archiver-1.2.0-linux-amd64.deb` |
| **Linux (AppImage)** | `PRISM-Archiver-1.2.0-linux-x86_64.AppImage` | `chmod +x *.AppImage && ./PRISM-Archiver-1.2.0-linux-x86_64.AppImage` |
| **Linux (tar.gz)** | `PRISM-Archiver-1.2.0-linux-x86_64.tar.gz` | 압축 해제 후 `./prism_archiver` 실행 |
| **Android (APK)** | `PRISM-Archiver-1.2.0-android.apk` | 기기에서 APK 설치 (영구 릴리즈 키스토어 서명, `arm64-v8a` & `x86_64` 내장) |
| **Android (Google Play)** | `PRISM-Archiver-1.2.0-android-playstore.aab` | Google Play Console 업로드용 공식 App Bundle |

---

## 브랜드 아이콘 & 앱 스토어 등록 에셋

- **로고 & 아이콘 패키지**: [`logo/`](logo/README.md) (`mark.svg`, `mark-playstore.svg`, `mark-foreground.svg`, `logo-dark/light.svg`, `png/`)
- **스토어 등록용 스크린샷 & 그래픽**: [`screenshots/`](screenshots/README.md) (`app-icon-512.png`, `play-feature-graphic-1024x500.png`, EN/KO 데스크톱 `1920×1080` · `2880×1800`, Android 폰 `1080×1920`, 태블릿 `1920×1200`)
- **스토어 등록 문구 (한/영)**: [`docs/STORE_LISTING_KO_EN.md`](docs/STORE_LISTING_KO_EN.md)
- **변경 이력**: [`CHANGELOG.md`](CHANGELOG.md)

---

## CLI 사용 예시 (`prism-archiver-cli`)

```bash
# 폴더를 AES-256 암호화 솔리드 .prism 아카이브로 압축 (레벨 3)
prism-archiver-cli compress backup.prism ./my_folder -l 3 -p "MyPassword"

# 아카이브 목록 및 PRISM 블록 텔레메트리 확인
prism-archiver-cli inspect backup.prism -p "MyPassword"

# 무결성 검증 & 해제
prism-archiver-cli verify backup.prism -p "MyPassword"
prism-archiver-cli extract backup.prism ./restored -p "MyPassword"

# PRISM vs ZIP 벤치마크
prism-archiver-cli bench ./my_folder
```

---

## 버전관리 & 소스 빌드

```bash
# 새 버전 일괄 동기화 (VERSION, pubspec.yaml, Cargo.toml, ffi.rs, version_manager.dart, README.md)
python3 scripts/bump_version.py 1.2.0
python3 scripts/bump_version.py --check --tag v1.2.0

# Rust 엔진 테스트 & 빌드
cargo test --manifest-path native/Cargo.toml --release
cargo build --manifest-path native/Cargo.toml --release

# Flutter 테스트 & Linux 릴리즈 빌드
flutter pub get && flutter analyze && flutter test
flutter build linux --release
```

## License

Dual-licensed under **MIT** or **Apache-2.0** (matching `MinaryHub/PRISM`).
