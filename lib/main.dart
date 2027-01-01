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

void main(List<String> args) {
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

class PrismArchiverApp extends StatelessWidget {
  final String? initialArchivePath;

  const PrismArchiverApp({super.key, this.initialArchivePath});

  @override
  Widget build(BuildContext context) {
    const seed = Color(0xFF38BDF8);
    final scheme = ColorScheme.fromSeed(
      seedColor: seed,
      brightness: Brightness.dark,
    ).copyWith(
      surface: const Color(0xFF0B1120),
      surfaceContainerHighest: const Color(0xFF162033),
    );

    return MaterialApp(
      title: 'PRISM Archiver',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        useMaterial3: true,
        brightness: Brightness.dark,
        colorScheme: scheme,
        scaffoldBackgroundColor: const Color(0xFF0B1120),
        cardTheme: CardThemeData(
          color: const Color(0xFF111B2E),
          elevation: 0,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: const BorderSide(color: Colors.white10),
          ),
        ),
        appBarTheme: const AppBarTheme(
          backgroundColor: Color(0xFF0F172A),
          elevation: 0,
          centerTitle: false,
        ),
      ),
      home: PrismHomeShell(initialArchivePath: initialArchivePath),
    );
  }
}

class PrismHomeShell extends StatefulWidget {
  final String? initialArchivePath;

  const PrismHomeShell({super.key, this.initialArchivePath});

  @override
  State<PrismHomeShell> createState() => _PrismHomeShellState();
}

class _PrismHomeShellState extends State<PrismHomeShell> {
  int _tabIndex = 0;
  bool _korean = true;
  ArchiveInspection? _currentInspection;
  String? _currentPassword;
  late final bool _nativeReady;
  late final String _engineVersion;

  @override
  void initState() {
    super.initState();
    _nativeReady = PrismFfi.isAvailable;
    _engineVersion = PrismFfi.engineVersion;

    if (widget.initialArchivePath != null) {
      _tabIndex = 1;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _openArchiveWithPasswordPrompt(widget.initialArchivePath!);
      });
    }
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
    final s = AppStrings(_korean);
    final wide = MediaQuery.of(context).size.width >= 840;

    final destinations = [
      (
        icon: Icons.compress_rounded,
        label: s.t('압축하기', 'Create'),
      ),
      (
        icon: Icons.unarchive_outlined,
        label: s.t('열기 · 풀기', 'Extract'),
      ),
      (
        icon: Icons.analytics_outlined,
        label: s.t('PRISM 인스펙터', 'Inspector'),
      ),
      (
        icon: Icons.speed_rounded,
        label: s.t('벤치마크', 'Benchmark'),
      ),
    ];

    final body = IndexedStack(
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
      appBar: AppBar(
        title: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(8),
              child: Image.asset(
                'assets/icon/app_icon.png',
                width: 30,
                height: 30,
                errorBuilder: (_, __, ___) =>
                    const Icon(Icons.change_history_rounded, color: Color(0xFF38BDF8)),
              ),
            ),
            const SizedBox(width: 10),
            Text(
              s.t('PRISM 압축', 'PRISM Archiver'),
              style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 18),
            ),
            const SizedBox(width: 10),
            if (wide)
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
                decoration: BoxDecoration(
                  color: _nativeReady
                      ? const Color(0xFF0E7490).withValues(alpha: 0.35)
                      : Colors.red.withValues(alpha: 0.3),
                  borderRadius: BorderRadius.circular(20),
                  border: Border.all(
                    color: _nativeReady
                        ? const Color(0xFF38BDF8).withValues(alpha: 0.4)
                        : Colors.redAccent,
                  ),
                ),
                child: Text(
                  _engineVersion,
                  style: const TextStyle(fontSize: 11, color: Color(0xFFBAE6FD)),
                ),
              ),
          ],
        ),
        actions: [
          TextButton.icon(
            onPressed: () => setState(() => _korean = !_korean),
            icon: const Icon(Icons.translate_rounded, size: 18),
            label: Text(_korean ? 'KO / EN' : 'EN / KO'),
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: Column(
        children: [
          if (!_nativeReady)
            MaterialBanner(
              backgroundColor: Colors.red.shade900,
              content: Text(
                s.t(
                  '네이티브 PRISM 엔진 라이브러리를 찾지 못했습니다. 실행 폴더에 libprism_archiver_ffi 가 있는지 확인하세요.',
                  'Native PRISM library not found. Ensure prism_archiver_ffi library is bundled alongside the executable.',
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () {},
                  child: const Text('OK'),
                ),
              ],
            ),
          Expanded(
            child: wide
                ? Row(
                    children: [
                      NavigationRail(
                        selectedIndex: _tabIndex,
                        extended: MediaQuery.of(context).size.width >= 1100,
                        backgroundColor: const Color(0xFF0F172A),
                        onDestinationSelected: (idx) =>
                            setState(() => _tabIndex = idx),
                        destinations: destinations
                            .map((d) => NavigationRailDestination(
                                  icon: Icon(d.icon),
                                  label: Text(d.label),
                                ))
                            .toList(),
                      ),
                      const VerticalDivider(width: 1, color: Colors.white10),
                      Expanded(child: body),
                    ],
                  )
                : body,
          ),
        ],
      ),
      bottomNavigationBar: wide
          ? null
          : NavigationBar(
              selectedIndex: _tabIndex,
              backgroundColor: const Color(0xFF0F172A),
              onDestinationSelected: (idx) => setState(() => _tabIndex = idx),
              destinations: destinations
                  .map((d) => NavigationDestination(
                        icon: Icon(d.icon),
                        label: d.label,
                      ))
                  .toList(),
            ),
    );
  }
}
