// Single-Source-of-Truth app version metadata, SemVer comparison, and bilingual changelog.

class SemVer implements Comparable<SemVer> {
  final int major;
  final int minor;
  final int patch;
  final String preRelease;

  const SemVer(this.major, this.minor, this.patch, [this.preRelease = '']);

  factory SemVer.parse(String raw) {
    final cleaned = raw.trim().replaceFirst(RegExp(r'^[vV]'), '');
    final withoutBuild = cleaned.split('+').first;
    final dashIdx = withoutBuild.indexOf('-');
    final core = dashIdx >= 0 ? withoutBuild.substring(0, dashIdx) : withoutBuild;
    final pre = dashIdx >= 0 ? withoutBuild.substring(dashIdx + 1) : '';
    final parts = core.split('.');
    final maj = parts.isNotEmpty ? int.tryParse(parts[0]) ?? 0 : 0;
    final min = parts.length > 1 ? int.tryParse(parts[1]) ?? 0 : 0;
    final pat = parts.length > 2 ? int.tryParse(parts[2]) ?? 0 : 0;
    return SemVer(maj, min, pat, pre);
  }

  @override
  int compareTo(SemVer other) {
    if (major != other.major) return major.compareTo(other.major);
    if (minor != other.minor) return minor.compareTo(other.minor);
    if (patch != other.patch) return patch.compareTo(other.patch);
    // Stable release (empty preRelease) is newer than any pre-release of the same core version
    if (preRelease.isEmpty && other.preRelease.isNotEmpty) return 1;
    if (preRelease.isNotEmpty && other.preRelease.isEmpty) return -1;
    return preRelease.compareTo(other.preRelease);
  }

  bool operator >(SemVer other) => compareTo(other) > 0;
  bool operator <(SemVer other) => compareTo(other) < 0;
  bool operator >=(SemVer other) => compareTo(other) >= 0;

  @override
  bool operator ==(Object other) =>
      other is SemVer &&
      major == other.major &&
      minor == other.minor &&
      patch == other.patch &&
      preRelease == other.preRelease;

  @override
  int get hashCode => Object.hash(major, minor, patch, preRelease);

  @override
  String toString() =>
      preRelease.isEmpty ? '$major.$minor.$patch' : '$major.$minor.$patch-$preRelease';
}

class ChangelogEntry {
  final String version;
  final String date;
  final String titleKo;
  final String titleEn;
  final List<String> highlightsKo;
  final List<String> highlightsEn;

  const ChangelogEntry({
    required this.version,
    required this.date,
    required this.titleKo,
    required this.titleEn,
    required this.highlightsKo,
    required this.highlightsEn,
  });
}

class AppVersionInfo {
  static const String currentVersion = '1.2.0';
  static const int buildNumber = 3;
  static const String codecVersion = '1.1.0';
  static const String archiveSpec = 'PRMA v1 / PRSM v2 / ZIP RFC 1951';
  static const String githubRepo = 'MinaryHub/prism-archiver';
  static const String releasesWebUrl = 'https://github.com/MinaryHub/prism-archiver/releases';
  static const String latestReleaseApiUrl =
      'https://api.github.com/repos/MinaryHub/prism-archiver/releases/latest';

  static String get fullVersionTag => 'v$currentVersion+$buildNumber';

  static const List<ChangelogEntry> changelog = [
    ChangelogEntry(
      version: 'v1.2.0',
      date: '2027-01-01',
      titleKo: '심플하고 세련된 미니멀 UI 전면 개편 (다크 · 라이트 테마)',
      titleEn: 'Minimalist Obsidian & Alabaster UI Redesign (Dark & Light)',
      highlightsKo: [
        '옵시디언 다크 & 알라바스터 라이트 듀얼 테마 및 상단 플로팅 필 내비게이션 적용',
        '불필요한 장식·중복 카드를 제거한 중앙 집중 워크스페이스(maxWidth 840px) 및 모바일 전용 슬림 독',
        '압축·풀기·인스펙터·벤치마크 전 화면의 한글 줄바꿈 및 숫자 정렬(tabular figures) 최적화',
        '새로운 미니멀 UI 기준으로 한/영 스토어 스크린샷 40장 및 Feature Graphic 전면 갱신',
      ],
      highlightsEn: [
        'New Obsidian Dark & Alabaster Light dual theme with floating segmented pill navigation',
        'Centered minimalist workspace (maxWidth 840px) and sleek custom mobile bottom dock',
        'Refined typography with tabular figures, concise labels, and zero awkward text wrapping',
        'Regenerated all 40 EN/KO store screenshots and Google Play Feature Graphics for v1.2.0',
      ],
    ),
    ChangelogEntry(
      version: 'v1.1.0',
      date: '2027-01-01',
      titleKo: '버전관리 · 자동 업데이트 · 스토어 아이콘 & 스크린샷 패키지',
      titleEn: 'Version Manager, Auto-Updater, Icon Suite & Store Assets',
      highlightsKo: [
        '인앱 버전관리 및 GitHub Releases 자동 업데이트 (SHA-256 무결성 검증 + OS별 설치파일 자동 매칭)',
        'Android 네이티브 PackageInstaller 세션 API 기반 원클릭 앱 내 APK 업데이트 지원',
        '단일 진실 원천(SSOT) 버전 관리 스크립트(scripts/bump_version.py) 및 Google Play .aab 자동 빌드',
        '벡터 마스터 로고(SVG), Android 적응형 아이콘, Windows 다중 해상도 ICO, 스토어 등록용 한/영 스크린샷',
      ],
      highlightsEn: [
        'In-app Version Manager & GitHub Releases Auto-Updater with SHA-256 digest verification',
        'Android native PackageInstaller Session API for seamless in-place APK upgrades',
        'Single-source-of-truth CLI version bumper, CI tag guard, and Google Play .aab release pipeline',
        'Vector master SVG brand kit, Android Adaptive Icons, multi-size ICO, and EN/KO store screenshots',
      ],
    ),
    ChangelogEntry(
      version: 'v1.0.0',
      date: '2027-01-01',
      titleKo: 'PRISM Archiver 최초 크로스플랫폼 정식 출시',
      titleEn: 'Initial Cross-Platform Release of PRISM Archiver',
      highlightsKo: [
        'MinaryHub/PRISM (prism-codec v1.1.0) 기반 다중 파일·폴더 .prism 아카이브 (솔리드 & 독립 압축)',
        'AES-256-GCM + PBKDF2-HMAC-SHA256 (200,000회) 파일 목록·데이터 전체 암호화',
        'PRISM 단일 스트림(.prsm) 100% SDK 호환 및 표준 .zip 압축·풀기·무결성 검사',
        'Windows(.exe/.zip), Linux(.deb/.AppImage/.tar.gz), Android(.apk) 설치파일 및 CLI 동시 배포',
      ],
      highlightsEn: [
        'Multi-file & folder .prism archives (Solid & Independent) powered by MinaryHub/PRISM v1.1.0',
        'AES-256-GCM + PBKDF2-HMAC-SHA256 (200,000 iterations) authenticated archive encryption',
        '100% SDK-compatible .prsm single-stream codec + standard .zip compress/extract/verify',
        'Official Windows, Linux, and Android installers plus standalone prism-archiver-cli',
      ],
    ),
  ];
}
