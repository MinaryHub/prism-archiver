// Bilingual Korean (default) / English localization helper for PRISM Archiver.

class AppStrings {
  final bool ko;
  const AppStrings(this.ko);

  String t(String korean, String english) => ko ? korean : english;

  String phaseLabel(int phase) {
    switch (phase) {
      case 1:
        return t('파일 목록 스캔 중...', 'Scanning files...');
      case 2:
        return t('PRISM 압축 진행 중...', 'Compressing with PRISM...');
      case 3:
        return t('AES-256-GCM 암호화 중...', 'Encrypting with AES-256-GCM...');
      case 4:
        return t('AES-256-GCM 복호화 중...', 'Decrypting with AES-256-GCM...');
      case 5:
        return t('압축 해제 중...', 'Extracting archive...');
      case 6:
        return t('무결성 검증 중 (CRC32 + 해시)...', 'Verifying integrity (CRC32 + Hash)...');
      case 7:
        return t('PRISM vs ZIP 벤치마크 실행 중...', 'Running PRISM vs ZIP benchmark...');
      default:
        return t('작업 처리 중...', 'Working...');
    }
  }

  String errorMessage(String code, String fallback) {
    switch (code) {
      case 'PASSWORD_REQUIRED':
        return t('암호로 보호된 아카이브입니다. 비밀번호를 입력하세요.', 'This archive is encrypted. Please enter the password.');
      case 'INVALID_PASSWORD':
        return t('비밀번호가 일치하지 않거나 암호화 파일이 손상되었습니다.', 'Incorrect password or damaged encrypted archive.');
      case 'CHECKSUM_MISMATCH':
        return t('무결성 체크섬(CRC32/해시) 불일치가 감지되었습니다.', 'Integrity checksum mismatch detected.');
      case 'UNSAFE_PATH':
        return t('보안상 위험한 경로(../ 등)가 포함되어 차단되었습니다.', 'Blocked unsafe archive path traversal.');
      case 'CANCELLED':
        return t('사용자가 작업을 취소했습니다.', 'Operation cancelled.');
      default:
        return fallback;
    }
  }
}
