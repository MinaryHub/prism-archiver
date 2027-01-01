import 'dart:io';

import 'package:material_ui/material_ui.dart';

import 'ffi/prism_ffi.dart';
import 'l10n/strings.dart';
import 'models/archive_models.dart';
import 'ui/benchmark_tab.dart';
import 'ui/create_tab.dart';
import 'ui/extract_tab.dart';
import 'ui/inspector_tab.dart';
import 'ui/path_browser_dialog.dart';
import 'ui/prism_theme.dart';
import 'ui/screenshot_harness.dart';
import 'ui/version_dialog.dart';
import 'version/auto_updater.dart';
import 'version/version_manager.dart';

void main(List<String> args) {
  final captureIdx = args.indexOf('--capture-screenshots');
  if (captureIdx >= 0 && captureIdx + 1 < args.length) {
    runApp(ScreenshotCaptureApp(outputDir: args[captureIdx + 1]));
    return;
  }

  String? initialArchive;
  for (final arg in args) {
    final trimmed = arg.trim();
    if (trimmed.isNotEmpty && File(trimmed).existsSync()) {
      final lower = trimmed.toLowerCase();
      if (lower.endsWith('.prism') ||
          lower.endsWith('.prsm') ||
          lower.endsWith('.zip')) {
        initialArchive = trimmed;
        break;
      }
    }
  }
  runApp(PrismArchiverApp(initialArchivePath: initialArchive));
}

class PrismArchiverApp extends StatefulWidget {
  final String? initialArchivePath;
  final bool enableAutoUpdateCheck;
  final bool initialDarkMode;

  const PrismArchiverApp({
    super.key,
    this.initialArchivePath,
    this.enableAutoUpdateCheck = true,
    this.initialDarkMode = true,
  });

  @override
  State<PrismArchiverApp> createState() => _PrismArchiverAppState();
}

class _PrismArchiverAppState extends State<PrismArchiverApp> {
  late bool _isDark;

  @override
  void initState() {
    super.initState();
    _isDark = widget.initialDarkMode;
  }

  @override
  Widget build(BuildContext context) {
    final palette = _isDark ? PrismPalette.dark : PrismPalette.light;
    return PrismThemeScope(
      palette: palette,
      child: MaterialApp(
        title: 'PRISM Archiver',
        debugShowCheckedModeBanner: false,
        theme: PrismPalette.buildThemeData(_isDark),
        home: PrismHomeShell(
          initialArchivePath: widget.initialArchivePath,
          enableAutoUpdateCheck: widget.enableAutoUpdateCheck,
          isDark: _isDark,
          onToggleTheme: () => setState(() => _isDark = !_isDark),
        ),
      ),
    );
  }
}

class PrismHomeShell extends StatefulWidget {
  final String? initialArchivePath;
  final bool enableAutoUpdateCheck;
  final bool isDark;
  final VoidCallback onToggleTheme;

  const PrismHomeShell({
    super.key,
    this.initialArchivePath,
    this.enableAutoUpdateCheck = true,
    required this.isDark,
    required this.onToggleTheme,
  });

  @override
  State<PrismHomeShell> createState() => _PrismHomeShellState();
}

class _PrismHomeShellState extends State<PrismHomeShell> {
  int _tabIndex = 0;
  bool _korean = true;
  ArchiveInspection? _currentInspection;
  String? _currentPassword;
  UpdateCheckResult? _latestUpdate;
  late final bool _nativeReady;

  @override
  void initState() {
    super.initState();
    _nativeReady = PrismFfi.isAvailable;

    if (widget.initialArchivePath != null) {
      _tabIndex = 1;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _openArchiveWithPasswordPrompt(widget.initialArchivePath!);
      });
    }

    if (widget.enableAutoUpdateCheck) {
      Future<void>.delayed(const Duration(seconds: 1), () async {
        final res = await AutoUpdaterService.checkForUpdate();
        if (mounted && res.success) {
          setState(() => _latestUpdate = res);
        }
      });
    }
  }

  void _openVersionDialog() {
    final s = AppStrings(_korean);
    showDialog<void>(
      context: context,
      builder: (_) => VersionUpdateDialog(
        s: s,
        initialUpdateResult: _latestUpdate,
        onUpdateChecked: (res) {
          if (mounted) setState(() => _latestUpdate = res);
        },
      ),
    );
  }

  Future<void> _openArchiveWithPasswordPrompt(
    String path, {
    String? password,
  }) async {
    final s = AppStrings(_korean);
    String? pwd = password;
    String? errorHint;

    while (true) {
      try {
        final info = await PrismFfi.inspectArchive(
          archivePath: path,
          password: pwd,
        );
        if (!mounted) return;
        setState(() {
          _currentInspection = info;
          _currentPassword = pwd;
          _tabIndex = 1;
        });
        return;
      } on PrismFfiException catch (e) {
        if (!mounted) return;
        if (e.errorCode == 'PASSWORD_REQUIRED' ||
            e.errorCode == 'INVALID_PASSWORD') {
          if (e.errorCode == 'INVALID_PASSWORD') {
            errorHint = s.errorMessage(e.errorCode, e.message);
          }
          final entered = await showPasswordPromptDialog(
            context: context,
            s: s,
            errorHint: errorHint,
          );
          if (entered == null) return;
          pwd = entered;
          continue;
        }
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(s.errorMessage(e.errorCode, e.message)),
            backgroundColor: Colors.red.shade800,
          ),
        );
        return;
      } catch (e) {
        if (!mounted) return;
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(e.toString()),
            backgroundColor: Colors.red.shade800,
          ),
        );
        return;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final s = AppStrings(_korean);
    final width = MediaQuery.of(context).size.width;
    final desktopNav = width >= 760;
    final showSubtitle = width >= 430;
    final hasUpdate = _latestUpdate?.hasUpdate == true;

    final navOptions = [
      PrismSegmentOption<int>(
        value: 0,
        label: s.t('압축', 'Compress'),
        icon: Icons.compress_rounded,
      ),
      PrismSegmentOption<int>(
        value: 1,
        label: s.t('풀기', 'Extract'),
        icon: Icons.unarchive_outlined,
      ),
      PrismSegmentOption<int>(
        value: 2,
        label: s.t('인스펙터', 'Inspector'),
        icon: Icons.analytics_outlined,
      ),
      PrismSegmentOption<int>(
        value: 3,
        label: s.t('벤치마크', 'Benchmark'),
        icon: Icons.speed_rounded,
      ),
    ];

    final content = IndexedStack(
      index: _tabIndex,
      children: [
        CreateArchiveTab(
          s: s,
          onOpenCreatedArchive: (path, pwd) {
            _openArchiveWithPasswordPrompt(path, password: pwd);
          },
        ),
        ExtractBrowseTab(
          s: s,
          inspection: _currentInspection,
          currentPassword: _currentPassword,
          onOpenArchive: (path, {password}) =>
              _openArchiveWithPasswordPrompt(path, password: password),
          onJumpToInspector: () => setState(() => _tabIndex = 2),
        ),
        BlockInspectorTab(
          s: s,
          inspection: _currentInspection,
          onJumpToExtract: () => setState(() => _tabIndex = 1),
        ),
        BenchmarkLabTab(s: s),
      ],
    );

    return Scaffold(
      backgroundColor: p.bg,
      body: SafeArea(
        child: Column(
          children: [
            // Slim 56px Minimalist Top Bar
            Container(
              height: 56,
              padding: EdgeInsets.symmetric(horizontal: desktopNav ? 20 : 14),
              decoration: BoxDecoration(
                color: p.headerBg,
                border: Border(bottom: BorderSide(color: p.border, width: 1)),
              ),
              child: Row(
                children: [
                  // Brand Left
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      ClipRRect(
                        borderRadius: BorderRadius.circular(7),
                        child: Image.asset(
                          'assets/icon/app_icon.png',
                          width: 26,
                          height: 26,
                          errorBuilder: (_, __, ___) => Icon(
                            Icons.change_history_rounded,
                            size: 24,
                            color: p.accent,
                          ),
                        ),
                      ),
                      const SizedBox(width: 9),
                      Text(
                        'PRISM',
                        style: TextStyle(
                          fontSize: 16,
                          fontWeight: FontWeight.w800,
                          letterSpacing: -0.4,
                          color: p.textPrimary,
                        ),
                      ),
                      if (showSubtitle) ...[
                        const SizedBox(width: 5),
                        Text(
                          s.t('압축', 'Archiver'),
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w500,
                            color: p.textSecondary,
                          ),
                        ),
                      ],
                    ],
                  ),

                  // Center Floating Segmented Pill Nav (Desktop / Tablet)
                  if (desktopNav) ...[
                    Expanded(
                      child: Center(
                        child: PrismSegmentedPills<int>(
                          options: navOptions,
                          value: _tabIndex,
                          onChanged: (idx) => setState(() => _tabIndex = idx),
                          compact: width < 920,
                        ),
                      ),
                    ),
                  ] else
                    const Spacer(),

                  // Right Utility Controls
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Tooltip(
                        message: s.t('버전관리 및 업데이트', 'Version & Updates'),
                        child: InkWell(
                          onTap: _openVersionDialog,
                          borderRadius: BorderRadius.circular(8),
                          child: Container(
                            height: 30,
                            padding: const EdgeInsets.symmetric(horizontal: 9),
                            decoration: BoxDecoration(
                              color: hasUpdate ? p.accentSoft : p.surfaceSubtle,
                              borderRadius: BorderRadius.circular(8),
                              border: Border.all(
                                color: hasUpdate ? p.accent : p.border,
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                if (hasUpdate)
                                  Container(
                                    width: 6,
                                    height: 6,
                                    margin: const EdgeInsets.only(right: 5),
                                    decoration: BoxDecoration(
                                      shape: BoxShape.circle,
                                      color: p.success,
                                    ),
                                  ),
                                Text(
                                  'v${AppVersionInfo.currentVersion}',
                                  style: tabularStyle(
                                    TextStyle(
                                      fontSize: 12,
                                      fontWeight: FontWeight.w600,
                                      color: p.textPrimary,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Tooltip(
                        message: widget.isDark
                            ? s.t('라이트 모드', 'Light Mode')
                            : s.t('다크 모드', 'Dark Mode'),
                        child: InkWell(
                          onTap: widget.onToggleTheme,
                          borderRadius: BorderRadius.circular(8),
                          child: Container(
                            width: 30,
                            height: 30,
                            decoration: BoxDecoration(
                              color: p.surfaceSubtle,
                              borderRadius: BorderRadius.circular(8),
                              border: Border.all(color: p.border),
                            ),
                            child: Icon(
                              widget.isDark
                                  ? Icons.light_mode_outlined
                                  : Icons.dark_mode_outlined,
                              size: 15,
                              color: p.textSecondary,
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Tooltip(
                        message: s.t('언어 전환', 'Switch Language'),
                        child: InkWell(
                          onTap: () => setState(() => _korean = !_korean),
                          borderRadius: BorderRadius.circular(8),
                          child: Container(
                            height: 30,
                            padding: const EdgeInsets.symmetric(horizontal: 8),
                            alignment: Alignment.center,
                            decoration: BoxDecoration(
                              color: p.surfaceSubtle,
                              borderRadius: BorderRadius.circular(8),
                              border: Border.all(color: p.border),
                            ),
                            child: Text(
                              _korean ? 'KO' : 'EN',
                              style: TextStyle(
                                fontSize: 11.5,
                                fontWeight: FontWeight.w700,
                                color: p.textSecondary,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),

            // Native engine warning banner if missing
            if (!_nativeReady)
              Container(
                width: double.infinity,
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                color: p.danger.withValues(alpha: 0.16),
                child: Text(
                  s.t(
                    '네이티브 PRISM 엔진 라이브러리를 찾지 못했습니다.',
                    'Native PRISM library not found.',
                  ),
                  style: TextStyle(fontSize: 12.5, color: p.danger),
                  textAlign: TextAlign.center,
                ),
              ),

            // Centered Minimalist Workspace Stage
            Expanded(
              child: Align(
                alignment: Alignment.topCenter,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 840),
                  child: content,
                ),
              ),
            ),

            // Slim 58px Custom Mobile Bottom Dock
            if (!desktopNav)
              Container(
                height: 58,
                decoration: BoxDecoration(
                  color: p.surface,
                  border: Border(top: BorderSide(color: p.border, width: 1)),
                ),
                child: Row(
                  children: navOptions.map((opt) {
                    final active = _tabIndex == opt.value;
                    return Expanded(
                      child: InkWell(
                        onTap: () => setState(() => _tabIndex = opt.value),
                        child: Stack(
                          alignment: Alignment.center,
                          children: [
                            if (active)
                              Positioned(
                                top: 0,
                                left: 22,
                                right: 22,
                                child: Container(
                                  height: 2,
                                  decoration: BoxDecoration(
                                    color: p.accent,
                                    borderRadius: BorderRadius.circular(2),
                                  ),
                                ),
                              ),
                            Column(
                              mainAxisAlignment: MainAxisAlignment.center,
                              children: [
                                Icon(
                                  opt.icon,
                                  size: 20,
                                  color: active ? p.accent : p.textMuted,
                                ),
                                const SizedBox(height: 3),
                                Text(
                                  opt.label,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 11,
                                    fontWeight: active
                                        ? FontWeight.w600
                                        : FontWeight.w500,
                                    color: active ? p.textPrimary : p.textMuted,
                                  ),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    );
                  }).toList(),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
