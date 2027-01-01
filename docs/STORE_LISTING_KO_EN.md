# PRISM Archiver — 앱 스토어 등록 문구 (Google Play · Microsoft Store · Flathub)

스토어 등록 시 그대로 복사해 붙여넣을 수 있도록 글자 수 제한에 맞춰 작성된 한국어/영어 메타데이터입니다.

---

## 한국어 (ko-KR)

### 앱 이름 (30자 이내)
`PRISM 압축 — 무손실 압축·풀기`

### 간단한 설명 (Google Play 80자 이내 — 현재 66자)
`차세대 PRISM 무손실 압축 엔진으로 .prism·.prsm·.zip 압축, AES-256 암호화, 블록 분석까지 한 번에!`

### 자세한 설명 (Google Play / Microsoft Store)
**PRISM 압축(PRISM Archiver)**은 차세대 무손실 데이터 압축 엔진 **MinaryHub/PRISM (`prism-codec`)**을 기반으로 개발된 크로스플랫폼 압축 및 풀기 프로그램입니다.

**주요 기능**
• **다중 파일·폴더 `.prism` 아카이브**: 유사 확장자 파일을 묶어 압축률을 극대화하는 솔리드(Solid) 모드와 파일별 빠른 선택 추출이 가능한 독립(Independent) 모드를 모두 지원합니다.
• **강력한 AES-256-GCM 암호화**: PBKDF2-HMAC-SHA256(200,000회) 키 파생을 사용해 데이터는 물론 내부 파일 목록까지 완전히 암호화하고, 1비트 변조도 즉시 탐지합니다.
• **`.prsm` & 표준 `.zip` 완벽 지원**: PRISM 개발자 SDK(C++, Rust, Java, C#, Python)와 100% 호환되는 `.prsm` 단일 스트림은 물론 기존 `.zip` 파일 압축·탐색·선택 해제·CRC32 검증을 지원합니다.
• **PRISM 블록 인스펙터**: ASTD 구조 변환(`Tabular`, `JsonSkeleton`, `Float32Pred`, `BwtMtf`, `LexDict`)과 엔트로피 백엔드(`CM-ARC`, `LZ-rANS`), 블록별 BPB를 시각적으로 확인할 수 있습니다.
• **실시간 벤치마크 랩**: 내 파일 또는 내장 혼합 코퍼스(JSON+CSV+Float32)로 PRISM `-1 / -3 / -9`와 표준 ZIP의 압축률·속도·100% 비트 일치 복원 여부를 직접 비교할 수 있습니다.
• **보안 & 오프라인 동작**: 경로 탈출 공격(Zip-Slip `../`)을 원천 차단하며, 모든 압축·복호화 작업은 100% 기기 로컬에서 수행되어 사용자 파일이 외부 서버로 전송되지 않습니다.

### 카테고리 & 태그
- 카테고리: `도구 (Tools)` / `유틸리티 (Utilities)`
- 키워드: `압축`, `압축풀기`, `PRISM`, `ZIP`, `AES-256`, `암호화`, `무손실압축`, `파일관리`

---

## English (en-US)

### App Name (<= 30 chars)
`PRISM Archiver — Lossless Zip`

### Short Description (<= 80 chars — 74 chars)
`Next-gen lossless archiver for .prism, .prsm & .zip with AES-256 & Lab.`

### Full Description (Google Play / Microsoft Store / Flathub)
**PRISM Archiver** is a fast, cross-platform lossless compression and extraction studio powered by the pure-Rust **MinaryHub/PRISM (`prism-codec`)** engine.

**Key Features**
• **Multi-File & Folder `.prism` Archives**: Choose Solid compression (clustering similar file types for maximum ratio) or Independent mode for instant selective extraction.
• **Authenticated AES-256-GCM Encryption**: Derives keys via PBKDF2-HMAC-SHA256 (200,000 iterations), encrypting both file entries and directory metadata with tamper detection.
• **`.prsm` SDK Compatibility & Standard `.zip`**: 100% bit-exact compatibility with `MinaryHub/PRISM` `.prsm` streams plus full `.zip` creation, search, selective extraction, and CRC32 verification.
• **PRISM Block Telemetry Inspector**: Inspect winning ASTD structural transforms (`Tabular`, `JsonSkeleton`, `Float32Pred`, `BwtMtf`, `LexDict`), entropy backends (`CM-ARC` / `LZ-rANS`), per-block BPB, and 64-bit frame hashes.
• **Live Benchmark Lab**: Compare PRISM `-1 / -3 / -9` against standard ZIP Deflate directly on your own files or the built-in mixed corpus.
• **Private & Secure by Design**: Built-in Zip-Slip (`../`) path traversal defense and 100% offline local processing.

---

## 개인정보 & 암호화 신고 안내 (Store Compliance)
- **데이터 수집 없음 (No Data Collected)**: 모든 파일 압축/해제/암호화는 기기 내부에서만 실행됩니다.
- **네트워크 사용**: 사용자가 직접 요청하거나 앱 시작 시 최신 릴리즈 버전 확인을 위해 GitHub Releases 공개 API(`api.github.com/repos/MinaryHub/prism-archiver/releases/latest`)만 읽기 전용으로 조회합니다.
- **암호화 고지**: 오픈소스 표준 AES-256-GCM 및 PBKDF2-HMAC-SHA256을 사용합니다.
