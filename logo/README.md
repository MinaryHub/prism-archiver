# PRISM Archiver 로고 & 아이콘 / Brand & Icon Suite

PRISM Archiver의 심볼 마크는 어두운 옵시디언 배지(`#070D1F` → `#102042`) 위에서 단일 백색광이 3D 유리 프리즘을 통과하며 5색 스펙트럼으로 분광되는 형상을 표현합니다. 프리즘 내부의 이중 셰브론(Chevron)은 다중 파일·폴더를 구조적으로 압축(ASTD)하고 무손실로 복원하는 엔진의 정체성을 상징합니다.

The PRISM Archiver mark depicts a faceted 3D glass prism dispersing a white beam into 5 spectral rays over an obsidian-midnight badge, with an interior compression chevron representing lossless ASTD structural archiving.

## 파일 목록 / Assets

| 파일 | 용도 / Usage | 규격 |
|---|---|---|
| `mark.svg` | 앱 아이콘 마스터 (라운드 스퀘어클) | 1024×1024 SVG |
| `mark-playstore.svg` | Google Play 스토어용 (여백·투명 없는 풀블리드) | 1024×1024 SVG |
| `mark-foreground.svg` | Android 적응형 아이콘 전경 (Safe Zone 66/108 준수) | 432×432 SVG |
| `logo-dark.svg` / `logo-dark-transparent.svg` | 다크 배경용 가로 워드마크 로고 | 1280×360 SVG |
| `logo-light.svg` / `logo-light-transparent.svg` | 라이트 배경용 가로 워드마크 로고 | 1280×360 SVG |
| `png/` | 고해상도 래스터 PNG 일괄 출력 | 512px / 1024px / 1280×360 |

## 브랜드 컬러 팔레트 / Color Palette

- **Obsidian Midnight (배경)**: `#070D1F` → `#0D1935` → `#102042`
- **Prism Cyan (메인)**: `#38BDF8` / `#0284C7`
- **Indigo Facet (보조)**: `#818CF8` / `#6366F1`
- **Spectral Dispersion Rays**: Coral `#FF5470`, Amber `#FFB84D`, Emerald `#34D399`, Cyan `#38BDF8`, Violet `#A78BFA`

## 재생성 명령 / Regenerate

```bash
python3 scripts/generate_icons.py
```
