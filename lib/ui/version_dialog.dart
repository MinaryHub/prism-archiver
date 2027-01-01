import 'package:material_ui/material_ui.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../version/auto_updater.dart';
import '../version/version_manager.dart';

/// Unified Version Management, GitHub Auto-Updater, Changelog & Engine Spec dialog/panel.
class VersionUpdateDialog extends StatefulWidget {
  final AppStrings s;
  final UpdateCheckResult? initialUpdateResult;
  final ValueChanged<UpdateCheckResult>? onUpdateChecked;
  final bool embedded;
  final int initialTab;

  const VersionUpdateDialog({
    super.key,
    required this.s,
    this.initialUpdateResult,
    this.onUpdateChecked,
    this.embedded = false,
    this.initialTab = 0,
  });

  @override
  State<VersionUpdateDialog> createState() => _VersionUpdateDialogState();
}

class _VersionUpdateDialogState extends State<VersionUpdateDialog> {
  late int _tab;
  bool _checking = false;
  bool _downloading = false;
  bool _installing = false;
  double _downloadProgress = 0.0;
  DownloadVerificationResult? _downloadResult;
  String? _statusMessage;
  bool _statusIsWarning = false;
  PackageInstallStatus? _lastInstallStatus;
  UpdateCheckResult? _updateResult;

  @override
  void initState() {
    super.initState();
    _tab = widget.initialTab;
    _updateResult = widget.initialUpdateResult;
  }

  Future<void> _checkForUpdates() async {
    setState(() {
      _checking = true;
      _statusMessage = null;
      _statusIsWarning = false;
    });
    final res = await AutoUpdaterService.checkForUpdate();
    if (!mounted) return;
    setState(() {
      _checking = false;
      _updateResult = res;
    });
    widget.onUpdateChecked?.call(res);
  }

  Future<void> _downloadAsset(
    ReleaseAssetInfo asset,
    ReleaseAssetInfo? checksumAsset,
  ) async {
    setState(() {
      _downloading = true;
      _downloadProgress = 0.0;
      _downloadResult = null;
      _statusMessage = null;
      _statusIsWarning = false;
      _lastInstallStatus = null;
    });
    final dl = await AutoUpdaterService.downloadAsset(
      asset,
      checksumAsset: checksumAsset,
      onProgress: (p) {
        if (mounted) setState(() => _downloadProgress = p);
      },
    );
    if (!mounted) return;
    final s = widget.s;
    setState(() {
      _downloading = false;
      _downloadResult = dl;
      if (dl.filePath == null) {
        _statusMessage = dl.errorMessage ??
            s.t('다운로드에 실패했습니다.', 'Failed to download update package.');
        _statusIsWarning = true;
      } else {
        _statusMessage = dl.sha256Verified
            ? s.t(
                '다운로드 및 SHA-256 무결성 검증 완료! 아래 버튼으로 설치를 시작하세요.',
                'Download & SHA-256 verification passed! Click Install to apply.',
              )
            : s.t(
                '다운로드 완료! 아래 버튼으로 설치를 시작하세요.',
                'Download complete! Click Install to apply.',
              );
        _statusIsWarning = false;
      }
    });
  }

  Future<void> _installDownloaded() async {
    final path = _downloadResult?.filePath;
    if (path == null || _installing) return;
    setState(() {
      _installing = true;
      _statusMessage = null;
      _statusIsWarning = false;
    });
    final status = await AutoUpdaterService.installDownloadedPackage(path);
    if (!mounted) return;
    final s = widget.s;
    setState(() {
      _installing = false;
      _lastInstallStatus = status;
      switch (status) {
        case PackageInstallStatus.started:
          _statusMessage = AutoUpdaterService.isAndroid
              ? s.t(
                  'Android 패키지 설치 세션을 시작했습니다. 시스템 확인 창에서 설치를 완료하세요.',
                  'Android PackageInstaller session started. Confirm installation in the system prompt.',
                )
              : s.t(
                  '설치 파일을 실행했습니다. 안내에 따라 업데이트를 완료하세요.',
                  'Installer launched. Follow the prompt to finish updating.',
                );
          _statusIsWarning = false;
          break;
        case PackageInstallStatus.permissionRequired:
          _statusMessage = s.t(
            '설정에서 "알 수 없는 앱 설치 허용"을 켠 뒤 다시 설치 버튼을 눌러주세요.',
            'Enable "Install unknown apps" in Android Settings, then tap Install again.',
          );
          _statusIsWarning = true;
          break;
        case PackageInstallStatus.signatureMismatch:
          _statusMessage = s.t(
            '서명 키가 다른 이전 버전이 설치되어 있습니다. 기존 앱 제거 후 새 APK를 설치하세요.',
            'Installed build uses a different signing key. Uninstall the old build first.',
          );
          _statusIsWarning = true;
          break;
        default:
          _statusMessage = s.t(
            '자동 실행에 실패했습니다. GitHub 릴리즈 페이지에서 직접 설치해 주세요.',
            'Could not launch installer automatically. Open GitHub Releases to install manually.',
          );
          _statusIsWarning = true;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.s;
    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Header
        Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(10),
              child: Image.asset(
                'assets/icon/app_icon.png',
                width: 40,
                height: 40,
                errorBuilder: (_, __, ___) => const Icon(
                  Icons.change_history_rounded,
                  color: Color(0xFF38BDF8),
                  size: 36,
                ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    s.t('버전관리 및 자동 업데이트', 'Version & Auto-Updater'),
                    style: const TextStyle(
                      fontSize: 17,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                  Text(
                    'PRISM Archiver ${AppVersionInfo.fullVersionTag} · ${AutoUpdaterService.currentPlatformLabel}',
                    style: const TextStyle(fontSize: 12, color: Colors.white60),
                  ),
                ],
              ),
            ),
            if (!widget.embedded)
              IconButton(
                icon: const Icon(Icons.close),
                onPressed: () => Navigator.of(context).pop(),
              ),
          ],
        ),
        const SizedBox(height: 14),
        SegmentedButton<int>(
          segments: [
            ButtonSegment(
              value: 0,
              icon: const Icon(Icons.system_update_alt_rounded, size: 16),
              label: Text(s.t('자동 업데이트', 'Auto Update')),
            ),
            ButtonSegment(
              value: 1,
              icon: const Icon(Icons.history_rounded, size: 16),
              label: Text(s.t('변경 이력', 'Changelog')),
            ),
            ButtonSegment(
              value: 2,
              icon: const Icon(Icons.memory_rounded, size: 16),
              label: Text(s.t('엔진 · 규격', 'Engine Specs')),
            ),
          ],
          selected: {_tab},
          onSelectionChanged: (sel) => setState(() => _tab = sel.first),
        ),
        const SizedBox(height: 14),
        Flexible(
          child: SingleChildScrollView(
            child: _tab == 0
                ? _buildUpdateTab(s)
                : _tab == 1
                    ? _buildChangelogTab(s)
                    : _buildSpecsTab(s),
          ),
        ),
      ],
    );

    if (widget.embedded) {
      return Padding(
        padding: const EdgeInsets.all(16),
        child: Card(
          child: Padding(
            padding: const EdgeInsets.all(18),
            child: content,
          ),
        ),
      );
    }

    return Dialog(
      backgroundColor: const Color(0xFF0F172A),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: const BorderSide(color: Colors.white12),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 640, maxHeight: 620),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: content,
        ),
      ),
    );
  }

  Widget _buildUpdateTab(AppStrings s) {
    final res = _updateResult;
    final hasUpdate = res?.hasUpdate == true;
    final matched = res?.matchedAsset;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Container(
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(12),
            color: hasUpdate
                ? const Color(0xFF0E7490).withValues(alpha: 0.25)
                : Colors.white.withValues(alpha: 0.04),
            border: Border.all(
              color: hasUpdate
                  ? const Color(0xFF38BDF8).withValues(alpha: 0.6)
                  : Colors.white12,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Icon(
                    hasUpdate
                        ? Icons.new_releases_rounded
                        : (res != null && res.success)
                            ? Icons.verified_rounded
                            : Icons.cloud_sync_outlined,
                    color: hasUpdate
                        ? const Color(0xFF38BDF8)
                        : (res != null && res.success)
                            ? const Color(0xFF4ADE80)
                            : Colors.white70,
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      res == null
                          ? s.t(
                              'GitHub Releases에서 최신 버전을 확인할 수 있습니다.',
                              'Check GitHub Releases for the latest installer.',
                            )
                          : !res.success
                              ? (res.errorMessage ??
                                  s.t('업데이트 확인 실패', 'Update check failed'))
                              : hasUpdate
                                  ? s.t(
                                      '새 버전 v${res.latestVersion} 업데이트 가능! (현재 v${res.currentVersion})',
                                      'Update available: v${res.latestVersion} (current v${res.currentVersion})',
                                    )
                                  : s.t(
                                      '최신 버전(v${res.currentVersion})을 사용 중입니다.',
                                      'You are up to date (v${res.currentVersion}).',
                                    ),
                      style: const TextStyle(fontWeight: FontWeight.bold),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  FilledButton.icon(
                    onPressed: _checking ? null : _checkForUpdates,
                    icon: _checking
                        ? const SizedBox(
                            width: 16,
                            height: 16,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.refresh_rounded, size: 18),
                    label: Text(
                      _checking
                          ? s.t('확인 중...', 'Checking...')
                          : s.t('업데이트 확인', 'Check for Updates'),
                    ),
                  ),
                  OutlinedButton.icon(
                    onPressed: () => AutoUpdaterService.openLocation(
                      res?.releasePageUrl ?? AppVersionInfo.releasesWebUrl,
                    ),
                    icon: const Icon(Icons.open_in_new_rounded, size: 16),
                    label: Text(s.t('GitHub 릴리즈 열기', 'Open GitHub Releases')),
                  ),
                ],
              ),
            ],
          ),
        ),
        if (matched != null) ...[
          const SizedBox(height: 12),
          Container(
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(12),
              color: const Color(0xFF111B2E),
              border: Border.all(color: Colors.white12),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  s.t('현재 OS 맞춤 설치파일', 'Matched Installer for This OS'),
                  style: const TextStyle(fontSize: 12, color: Colors.white60),
                ),
                const SizedBox(height: 4),
                Row(
                  children: [
                    const Icon(Icons.install_desktop_rounded,
                        color: Color(0xFFA78BFA), size: 20),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        '${matched.name} (${matched.sizeLabel})',
                        style: const TextStyle(fontWeight: FontWeight.bold),
                      ),
                    ),
                    if (res?.checksumAsset != null)
                      const Chip(
                        visualDensity: VisualDensity.compact,
                        avatar: Icon(Icons.verified_user, size: 14, color: Color(0xFF4ADE80)),
                        label: Text('SHA-256', style: TextStyle(fontSize: 11)),
                      ),
                  ],
                ),
                if (_downloading) ...[
                  const SizedBox(height: 10),
                  LinearProgressIndicator(
                    value: _downloadProgress,
                    minHeight: 7,
                    borderRadius: BorderRadius.circular(4),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    '${(_downloadProgress * 100).toStringAsFixed(1)}%',
                    style: const TextStyle(fontSize: 11, color: Colors.white70),
                  ),
                ],
                const SizedBox(height: 10),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    FilledButton.tonalIcon(
                      onPressed: _downloading
                          ? null
                          : () => _downloadAsset(matched, res?.checksumAsset),
                      icon: const Icon(Icons.download_rounded, size: 18),
                      label: Text(
                        _downloading
                            ? s.t('다운로드 중...', 'Downloading...')
                            : s.t('설치파일 다운로드 + SHA-256 검증', 'Download & Verify'),
                      ),
                    ),
                    if (_downloadResult?.filePath != null)
                      FilledButton.icon(
                        onPressed: _installing ? null : _installDownloaded,
                        icon: const Icon(Icons.play_for_work_rounded, size: 18),
                        label: Text(s.t('설치 실행', 'Install Update')),
                      ),
                    if (_lastInstallStatus ==
                        PackageInstallStatus.signatureMismatch)
                      OutlinedButton.icon(
                        onPressed: AutoUpdaterService.requestUninstallSelf,
                        icon: const Icon(Icons.delete_outline, size: 18),
                        label: Text(s.t('기존 앱 제거', 'Uninstall Old Build')),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ],
        if (_statusMessage != null) ...[
          const SizedBox(height: 10),
          Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(8),
              color: _statusIsWarning
                  ? Colors.orange.withValues(alpha: 0.16)
                  : Colors.green.withValues(alpha: 0.14),
              border: Border.all(
                color: _statusIsWarning
                    ? Colors.orangeAccent.withValues(alpha: 0.5)
                    : Colors.greenAccent.withValues(alpha: 0.4),
              ),
            ),
            child: Text(_statusMessage!, style: const TextStyle(fontSize: 12)),
          ),
        ],
        if (res != null && res.releaseNotes.trim().isNotEmpty) ...[
          const SizedBox(height: 12),
          Text(
            s.t('릴리즈 노트 (${res.releaseTitle})', 'Release Notes (${res.releaseTitle})'),
            style: const TextStyle(fontSize: 12, fontWeight: FontWeight.bold),
          ),
          const SizedBox(height: 6),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(8),
              color: Colors.black26,
              border: Border.all(color: Colors.white10),
            ),
            child: Text(
              res.releaseNotes.length > 700
                  ? '${res.releaseNotes.substring(0, 700)}...'
                  : res.releaseNotes,
              style: const TextStyle(fontSize: 11, color: Colors.white70),
            ),
          ),
        ],
      ],
    );
  }

  Widget _buildChangelogTab(AppStrings s) {
    return Column(
      children: AppVersionInfo.changelog.map((entry) {
        final highlights = s.ko ? entry.highlightsKo : entry.highlightsEn;
        return Container(
          margin: const EdgeInsets.only(bottom: 10),
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(12),
            color: const Color(0xFF111B2E),
            border: Border.all(color: Colors.white12),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                    decoration: BoxDecoration(
                      color: const Color(0xFF38BDF8).withValues(alpha: 0.2),
                      borderRadius: BorderRadius.circular(6),
                    ),
                    child: Text(
                      entry.version,
                      style: const TextStyle(
                        fontWeight: FontWeight.bold,
                        color: Color(0xFF7DD3FC),
                        fontSize: 12,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      s.ko ? entry.titleKo : entry.titleEn,
                      style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                    ),
                  ),
                  Text(entry.date,
                      style: const TextStyle(fontSize: 11, color: Colors.white54)),
                ],
              ),
              const SizedBox(height: 8),
              ...highlights.map(
                (h) => Padding(
                  padding: const EdgeInsets.only(bottom: 4),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text('• ', style: TextStyle(color: Color(0xFF38BDF8))),
                      Expanded(
                        child: Text(h,
                            style: const TextStyle(fontSize: 12, color: Colors.white70)),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        );
      }).toList(),
    );
  }

  Widget _buildSpecsTab(AppStrings s) {
    final rows = [
      (s.t('앱 버전', 'App Version'), AppVersionInfo.fullVersionTag),
      (s.t('네이티브 엔진', 'Native Engine'), PrismFfi.engineVersion),
      (s.t('FFI ABI 버전', 'FFI ABI Version'), PrismFfi.isAvailable ? 'v${PrismFfi.abiVersion}' : 'N/A'),
      (s.t('PRISM 코덱', 'PRISM Codec'), 'prism-codec v${AppVersionInfo.codecVersion} (MinaryHub/PRISM)'),
      (s.t('아카이브 규격', 'Archive Specs'), AppVersionInfo.archiveSpec),
      (s.t('암호화 규격', 'Encryption'), 'AES-256-GCM + PBKDF2-HMAC-SHA256 (200,000 iters)'),
      (s.t('저장소', 'Repository'), 'https://github.com/${AppVersionInfo.githubRepo}'),
    ];
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(12),
        color: const Color(0xFF111B2E),
        border: Border.all(color: Colors.white12),
      ),
      child: Column(
        children: rows.map((r) {
          return Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(
                  width: 130,
                  child: Text(r.$1,
                      style: const TextStyle(fontSize: 12, color: Colors.white60)),
                ),
                Expanded(
                  child: Text(r.$2,
                      style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
                ),
              ],
            ),
          );
        }).toList(),
      ),
    );
  }
}
