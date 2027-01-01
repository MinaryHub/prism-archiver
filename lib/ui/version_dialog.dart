import 'package:material_ui/material_ui.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../version/auto_updater.dart';
import '../version/version_manager.dart';
import 'prism_theme.dart';

/// Unified Version Management, GitHub Auto-Updater, Changelog & Engine Spec modal/panel.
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
                '다운로드 및 SHA-256 검증 완료. 설치 실행을 눌러 업데이트하세요.',
                'Download & SHA-256 verified. Tap Install Update to apply.',
              )
            : s.t(
                '다운로드 완료. 설치 실행을 눌러 업데이트하세요.',
                'Download complete. Tap Install Update to apply.',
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
                  'Android 설치 세션을 시작했습니다. 시스템 창에서 설치를 확인하세요.',
                  'Android PackageInstaller session started. Confirm in system prompt.',
                )
              : s.t(
                  '설치 파일을 실행했습니다.',
                  'Installer launched.',
                );
          _statusIsWarning = false;
          break;
        case PackageInstallStatus.permissionRequired:
          _statusMessage = s.t(
            '설정에서 "알 수 없는 앱 설치 허용"을 켠 뒤 다시 시도하세요.',
            'Enable "Install unknown apps" in Android Settings, then retry.',
          );
          _statusIsWarning = true;
          break;
        case PackageInstallStatus.signatureMismatch:
          _statusMessage = s.t(
            '서명 키가 다른 이전 버전입니다. 기존 앱 제거 후 설치하세요.',
            'Different signing key detected. Uninstall old build first.',
          );
          _statusIsWarning = true;
          break;
        default:
          _statusMessage = s.t(
            '자동 실행에 실패했습니다. GitHub 릴리즈에서 직접 받아주세요.',
            'Could not launch installer automatically. Open GitHub Releases.',
          );
          _statusIsWarning = true;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final s = widget.s;
    final compact = MediaQuery.of(context).size.width < 560;

    final body = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(10),
              child: Image.asset(
                'assets/icon/app_icon.png',
                width: 36,
                height: 36,
                errorBuilder: (_, __, ___) => Icon(
                  Icons.change_history_rounded,
                  color: p.accent,
                  size: 32,
                ),
              ),
            ),
            const SizedBox(width: 11),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    s.t('버전 및 자동 업데이트', 'Version & Auto-Updater'),
                    style: TextStyle(
                      fontSize: 16,
                      fontWeight: FontWeight.w700,
                      color: p.textPrimary,
                    ),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    'PRISM ${AppVersionInfo.fullVersionTag} · ${AutoUpdaterService.currentPlatformLabel}',
                    style: tabularStyle(
                      TextStyle(fontSize: 12, color: p.textSecondary),
                    ),
                  ),
                ],
              ),
            ),
            if (!widget.embedded)
              IconButton(
                icon: Icon(Icons.close, size: 18, color: p.textSecondary),
                visualDensity: VisualDensity.compact,
                onPressed: () => Navigator.of(context).pop(),
              ),
          ],
        ),
        const SizedBox(height: 14),
        PrismSegmentedPills<int>(
          expand: true,
          compact: compact,
          value: _tab,
          options: [
            PrismSegmentOption(
              value: 0,
              icon: Icons.system_update_alt_rounded,
              label: s.t('업데이트', 'Updates'),
            ),
            PrismSegmentOption(
              value: 1,
              icon: Icons.history_rounded,
              label: s.t('변경 이력', 'Changelog'),
            ),
            PrismSegmentOption(
              value: 2,
              icon: Icons.memory_rounded,
              label: s.t('규격', 'Specs'),
            ),
          ],
          onChanged: (idx) => setState(() => _tab = idx),
        ),
        const SizedBox(height: 14),
        Flexible(
          child: SingleChildScrollView(
            child: _tab == 0
                ? _buildUpdateTab(p, s)
                : _tab == 1
                    ? _buildChangelogTab(p, s)
                    : _buildSpecsTab(p, s),
          ),
        ),
      ],
    );

    if (widget.embedded) {
      return Padding(
        padding: EdgeInsets.all(compact ? 14 : 24),
        child: PrismSurface(
          padding: EdgeInsets.all(compact ? 16 : 20),
          child: body,
        ),
      );
    }

    return Dialog(
      backgroundColor: p.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: p.border),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 600, maxHeight: 600),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: body,
        ),
      ),
    );
  }

  Widget _buildUpdateTab(PrismPalette p, AppStrings s) {
    final res = _updateResult;
    final hasUpdate = res?.hasUpdate == true;
    final matched = res?.matchedAsset;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        PrismSurface(
          padding: const EdgeInsets.all(14),
          color: hasUpdate ? p.accentSoft : p.surfaceSubtle,
          borderColor: hasUpdate ? p.accent.withValues(alpha: 0.5) : p.border,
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
                    size: 18,
                    color: hasUpdate
                        ? p.accent
                        : (res != null && res.success)
                            ? p.success
                            : p.textSecondary,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      res == null
                          ? s.t(
                              'GitHub Releases에서 최신 버전을 확인합니다.',
                              'Check GitHub Releases for the latest build.',
                            )
                          : !res.success
                              ? (res.errorMessage ?? s.t('확인 실패', 'Check failed'))
                              : hasUpdate
                                  ? s.t(
                                      '새 버전 v${res.latestVersion} 사용 가능 (현재 v${res.currentVersion})',
                                      'Update v${res.latestVersion} available (current v${res.currentVersion})',
                                    )
                                  : s.t(
                                      '최신 버전(v${res.currentVersion})을 사용 중입니다.',
                                      'Up to date (v${res.currentVersion}).',
                                    ),
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w600,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  PrismPrimaryButton(
                    onPressed: _checking ? null : _checkForUpdates,
                    icon: Icons.refresh_rounded,
                    label: _checking
                        ? s.t('확인 중...', 'Checking...')
                        : s.t('업데이트 확인', 'Check Now'),
                    height: 36,
                  ),
                  PrismGhostButton(
                    onPressed: () => AutoUpdaterService.openLocation(
                      res?.releasePageUrl ?? AppVersionInfo.releasesWebUrl,
                    ),
                    icon: Icons.open_in_new_rounded,
                    label: s.t('릴리즈 페이지', 'Releases'),
                    height: 36,
                  ),
                ],
              ),
            ],
          ),
        ),
        if (matched != null) ...[
          const SizedBox(height: 12),
          PrismSurface(
            padding: const EdgeInsets.all(14),
            color: p.surfaceSubtle,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(Icons.install_desktop_rounded, size: 17, color: p.accent),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        '${matched.name} (${matched.sizeLabel})',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: tabularStyle(
                          TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                            color: p.textPrimary,
                          ),
                        ),
                      ),
                    ),
                    if (res?.checksumAsset != null)
                      PrismBadge(
                        icon: Icons.verified_user_rounded,
                        label: 'SHA-256',
                        color: p.success,
                      ),
                  ],
                ),
                if (_downloading) ...[
                  const SizedBox(height: 10),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(3),
                    child: LinearProgressIndicator(
                      value: _downloadProgress,
                      minHeight: 5,
                      color: p.accent,
                      backgroundColor: p.border,
                    ),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    '${(_downloadProgress * 100).toStringAsFixed(1)}%',
                    style: tabularStyle(
                      TextStyle(fontSize: 11.5, color: p.textSecondary),
                    ),
                  ),
                ],
                const SizedBox(height: 10),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    PrismGhostButton(
                      onPressed: _downloading
                          ? null
                          : () => _downloadAsset(matched, res?.checksumAsset),
                      icon: Icons.download_rounded,
                      label: _downloading
                          ? s.t('다운로드 중...', 'Downloading...')
                          : s.t('다운로드 · 검증', 'Download & Verify'),
                      height: 35,
                    ),
                    if (_downloadResult?.filePath != null)
                      PrismPrimaryButton(
                        onPressed: _installing ? null : _installDownloaded,
                        icon: Icons.play_for_work_rounded,
                        label: s.t('설치 실행', 'Install'),
                        height: 35,
                      ),
                    if (_lastInstallStatus ==
                        PackageInstallStatus.signatureMismatch)
                      PrismGhostButton(
                        onPressed: AutoUpdaterService.requestUninstallSelf,
                        icon: Icons.delete_outline,
                        label: s.t('기존 앱 제거', 'Uninstall Old'),
                        height: 35,
                        tint: p.danger,
                      ),
                  ],
                ),
              ],
            ),
          ),
        ],
        if (_statusMessage != null) ...[
          const SizedBox(height: 10),
          PrismSurface(
            padding: const EdgeInsets.all(10),
            color: _statusIsWarning
                ? p.danger.withValues(alpha: 0.12)
                : p.successSoft,
            borderColor: (_statusIsWarning ? p.danger : p.success)
                .withValues(alpha: 0.4),
            child: Text(
              _statusMessage!,
              style: TextStyle(fontSize: 12.5, color: p.textPrimary),
            ),
          ),
        ],
        if (res != null && res.releaseNotes.trim().isNotEmpty) ...[
          const SizedBox(height: 12),
          Text(
            res.releaseTitle,
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w600,
              color: p.textSecondary,
            ),
          ),
          const SizedBox(height: 6),
          PrismSurface(
            padding: const EdgeInsets.all(12),
            color: p.surfaceSubtle,
            child: Text(
              res.releaseNotes.length > 520
                  ? '${res.releaseNotes.substring(0, 520)}…'
                  : res.releaseNotes,
              style: TextStyle(fontSize: 12, color: p.textSecondary, height: 1.45),
            ),
          ),
        ],
      ],
    );
  }

  Widget _buildChangelogTab(PrismPalette p, AppStrings s) {
    return Column(
      children: AppVersionInfo.changelog.map((entry) {
        final items = s.ko ? entry.highlightsKo : entry.highlightsEn;
        return Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: PrismSurface(
            padding: const EdgeInsets.all(14),
            color: p.surfaceSubtle,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    PrismBadge(label: entry.version, color: p.accent),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        s.ko ? entry.titleKo : entry.titleEn,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13,
                          fontWeight: FontWeight.w700,
                          color: p.textPrimary,
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Text(
                      entry.date,
                      style: tabularStyle(
                        TextStyle(fontSize: 11, color: p.textMuted),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                ...items.map(
                  (h) => Padding(
                    padding: const EdgeInsets.only(bottom: 4),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('· ',
                            style: TextStyle(
                                color: p.accent, fontWeight: FontWeight.bold)),
                        Expanded(
                          child: Text(
                            h,
                            style: TextStyle(
                              fontSize: 12,
                              color: p.textSecondary,
                              height: 1.38,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        );
      }).toList(),
    );
  }

  Widget _buildSpecsTab(PrismPalette p, AppStrings s) {
    final rows = [
      (s.t('앱 버전', 'Version'), AppVersionInfo.fullVersionTag),
      (s.t('네이티브 엔진', 'Engine'), PrismFfi.engineVersion),
      (
        s.t('FFI ABI', 'FFI ABI'),
        PrismFfi.isAvailable ? 'v${PrismFfi.abiVersion}' : 'N/A',
      ),
      (s.t('PRISM 코덱', 'Codec'), 'prism-codec v${AppVersionInfo.codecVersion}'),
      (s.t('지원 포맷', 'Formats'), AppVersionInfo.archiveSpec),
      (
        s.t('암호화', 'Encryption'),
        'AES-256-GCM + PBKDF2-HMAC-SHA256 (200k)',
      ),
      (s.t('저장소', 'Repository'), 'github.com/${AppVersionInfo.githubRepo}'),
    ];
    return PrismSurface(
      padding: const EdgeInsets.all(14),
      color: p.surfaceSubtle,
      child: Column(
        children: rows.map((r) {
          return Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(
                  width: 100,
                  child: Text(
                    r.$1,
                    style: TextStyle(fontSize: 12, color: p.textMuted),
                  ),
                ),
                Expanded(
                  child: Text(
                    r.$2,
                    style: tabularStyle(
                      TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                ),
              ],
            ),
          );
        }).toList(),
      ),
    );
  }
}
