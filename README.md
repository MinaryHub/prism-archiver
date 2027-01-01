# PRISM Archiver (`PRISM 압축`)

> 차세대 무손실 데이터 압축 엔진 **[MinaryHub/PRISM](https://github.com/MinaryHub/PRISM)** (`prism-codec v1.1.0`)으로 만든 크로스플랫폼 압축 및 풀기 프로그램
> **Windows · Linux · Android** 공식 설치파일 제공 · `.prism` / `.prsm` / `.zip` · AES-256-GCM 암호화

---

## 주요 기능

1. **다중 파일·폴더 PRISM 아카이브 (`.prism`)**
   - **솔리드(Solid) 모드**: 유사 확장자 파일을 자동 군집화해 PRISM ASTD + CM-ARC 압축률을 극대화
   - **독립(Independent) 모드**: 파일별 독립 `.prsm` 프레임으로 빠른 선택 추출 지원
   - **AES-256-GCM 암호화**: PBKDF2-HMAC-SHA256 (200,000회) 키 파생으로 디렉터리 인덱스와 데이터를 모두 암호화·인증
2. **PRISM 단일 파일 스트림 (`.prsm`)**
   - `MinaryHub/PRISM` v1.1.0 개발자 SDK(C++, Rust, Java, C#, Python) 및 CLI와 100% 비트 호환
3. **표준 ZIP (`.zip`) 완벽 지원**
   - 일반 `.zip` 아카이브 생성, 내부 파일 검색, 선택 해제, CRC32 무결성 검증
4. **PRISM 블록 인스펙터 & 실시간 벤치마크**
   - PRISM 엔진이 블록별로 선택한 구조 변환(`Tabular`, `JsonSkeleton`, `Float32Pred`, `BwtMtf`, `LexDict`, `X86Bcj`)과 엔트로피 백엔드(`CM-ARC-Ultra`, `CM-ARC-Lite`, `LZ-rANS`), BPB, CRC32를 시각화
   - 내 파일 또는 내장 혼합 코퍼스로 `PRISM -1 / -3 / -9` vs `ZIP (Deflate)` 실시간 비교
5. **보안 & 무결성**
   - Zip-Slip (`../`, 절대경로, 드라이브 경로) 경로 탈출 원천 차단
   - 파일별 IEEE CRC32 + PRISM 64-bit 프레임 해시 검증

---

## 설치파일 다운로드 ([GitHub Releases](https://github.com/MinaryHub/prism-archiver/releases))

| 플랫폼 | 설치파일 | 설치 방법 |
|---|---|---|
| **Windows (x64)** | `PRISM-Archiver-1.0.0-windows-x64-setup.exe` | 설치 마법사 실행 (`.prism`/`.prsm` 파일 연결 지원) |
| **Windows (포터블)** | `PRISM-Archiver-1.0.0-windows-x64-portable.zip` | 압축 해제 후 `prism_archiver.exe` 실행 |
| **Linux (Debian/Ubuntu)** | `PRISM-Archiver-1.0.0-linux-amd64.deb` | `sudo apt install ./PRISM-Archiver-1.0.0-linux-amd64.deb` |
| **Linux (AppImage)** | `PRISM-Archiver-1.0.0-linux-x86_64.AppImage` | `chmod +x *.AppImage && ./PRISM-Archiver-1.0.0-linux-x86_64.AppImage` |
| **Linux (tar.gz)** | `PRISM-Archiver-1.0.0-linux-x86_64.tar.gz` | 압축 해제 후 `./prism_archiver` 실행 |
| **Android (APK)** | `PRISM-Archiver-1.0.0-android.apk` | 기기에서 APK 설치 (arm64-v8a & x86_64 네이티브 Rust 엔진 내장) |

---

## CLI 사용 예시 (`prism-archiver-cli`)

```bash
# 폴더를 AES-256 암호화 솔리드 .prism 아카이브로 압축 (레벨 3)
prism-archiver-cli compress backup.prism ./my_folder -l 3 -p "MyPassword"

# 아카이브 목록 및 PRISM 블록 텔레메트리 확인
prism-archiver-cli inspect backup.prism -p "MyPassword"

# 무결성 검증
prism-archiver-cli verify backup.prism -p "MyPassword"

# 전체 또는 특정 파일만 선택 해제
prism-archiver-cli extract backup.prism ./restored -p "MyPassword"
prism-archiver-cli extract backup.prism ./restored -p "MyPassword" -s my_folder/data.csv

# PRISM vs ZIP 벤치마크
prism-archiver-cli bench ./my_folder
```

---

## 소스 빌드 방법

```bash
# 1. Rust 네이티브 FFI 라이브러리 & CLI 빌드 및 테스트
cargo test --manifest-path native/Cargo.toml --release
cargo build --manifest-path native/Cargo.toml --release

# 2. Flutter 앱 테스트 & 빌드 (Linux 예시)
flutter pub get
flutter test
flutter build linux --release
cp native/target/release/libprism_archiver_ffi.so build/linux/x64/release/bundle/lib/
```

## License

Dual-licensed under **MIT** or **Apache-2.0** (matching `MinaryHub/PRISM`).
