import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import '../version/auto_updater.dart';
import '../version/version_manager.dart';
import 'benchmark_tab.dart';
import 'create_tab.dart';
import 'extract_tab.dart';
import 'inspector_tab.dart';
import 'version_dialog.dart';

/// Live Flutter + real Rust FFI headless screenshot capture harness.
/// Invoked when PRISM Archiver is launched with `--capture-screenshots <out_dir>`.
class ScreenshotCaptureApp extends StatefulWidget {
  final String outputDir;

  const ScreenshotCaptureApp({super.key, required this.outputDir});

  @override
  State<ScreenshotCaptureApp> createState() => _ScreenshotCaptureAppState();
}

class _CaptureJob {
  final String folder;
  final double logicalW;
  final double logicalH;
  final double dpr;
  final bool korean;
  final int shotIndex;
  final String fileName;

  const _CaptureJob({
    required this.folder,
    required this.logicalW,
    required this.logicalH,
    required this.dpr,
    required this.korean,
    required this.shotIndex,
    required this.fileName,
  });
}

class _ScreenshotCaptureAppState extends State<ScreenshotCaptureApp> {
  final GlobalKey _boundaryKey = GlobalKey();
  bool _ready = false;
  late List<String> _sampleInputs;
  late CreateResult _createResult;
  late ArchiveInspection _inspection;
  late VerifyResult _verifyResult;
  late BenchmarkResult _benchResult;
  late UpdateCheckResult _updateSample;
  Directory? _tmpDir;

  _CaptureJob? _activeJob;
  String _status = 'Initializing real Rust PRISM FFI dataset...';

  @override
  void initState() {
    super.initState();
    _prepareAndCapture();
  }

  Future<void> _prepareAndCapture() async {
    try {
      final tmp = await Directory.systemTemp.createTemp('prism_store_capture_');
      _tmpDir = tmp;
      final proj = Directory('${tmp.path}/PRISM_Dataset');
      await Directory('${proj.path}/telemetry').create(recursive: true);
      await Directory('${proj.path}/docs').create(recursive: true);

      // Build rich heterogeneous dataset (JSON + CSV + Float32 + Korean Markdown)
      final jsonBuf = StringBuffer();
      for (int i = 0; i < 1200; i++) {
        jsonBuf.writeln(
          '{"seq":${500000 + i},"ts":"2027-01-01T09:${(i ~/ 60) % 60}:${i % 60}.${(i * 37) % 1000}Z","node":"kr-seoul-${i % 8}","temp":${(36.2 + (i % 40) * 0.04).toStringAsFixed(2)},"ok":true}',
        );
      }
      final jsonFile = File('${proj.path}/telemetry/events.ndjson');
      await jsonFile.writeAsString(jsonBuf.toString());

      final csvBuf = StringBuffer('timestamp,sensor_id,temp_c,pressure_kpa,status\n');
      for (int i = 0; i < 1600; i++) {
        csvBuf.writeln(
          '179876${(i * 3).toString().padLeft(4, '0')},S-${(i % 10).toString().padLeft(2, '0')},${(21.4 + i * 0.0015).toStringAsFixed(3)},${(101.25 + (i % 20) * 0.01).toStringAsFixed(2)},OK',
        );
      }
      final csvFile = File('${proj.path}/telemetry/sensors.csv');
      await csvFile.writeAsString(csvBuf.toString());

      final mdFile = File('${proj.path}/docs/안내문서_KO.md');
      await mdFile.writeAsString(
        '# PRISM 무손실 압축 엔진 테스트 데이터\n\n'
        '${List.generate(180, (i) => '- 블록 #$i: ASTD 구조 분해 + CM-ARC 엔트로피 코딩 무손실 검증 완료').join('\n')}\n',
      );

      final waveBytes = <int>[];
      for (int i = 0; i < 16000; i++) {
        final v = ((i % 200) - 100) / 100.0;
        final bd = ByteData(4)..setFloat32(0, v, Endian.little);
        waveBytes.addAll(bd.buffer.asUint8List());
      }
      final waveFile = File('${proj.path}/telemetry/waveform.f32');
      await waveFile.writeAsBytes(waveBytes);

      final archivePath = '${tmp.path}/PRISM_Dataset_v1.1.0.prism';
      _sampleInputs = [jsonFile.path, csvFile.path, waveFile.path, mdFile.path];

      _createResult = await PrismFfi.createArchive(
        inputPaths: [proj.path],
        outputPath: archivePath,
        format: 'prism',
        level: 3,
        solid: true,
        password: 'PrismStorePreview!2027',
      );
      _inspection = await PrismFfi.inspectArchive(
        archivePath: archivePath,
        password: 'PrismStorePreview!2027',
      );
      _verifyResult = await PrismFfi.verifyArchive(
        archivePath: archivePath,
        password: 'PrismStorePreview!2027',
      );
      _benchResult = await PrismFfi.runBenchmark();

      _updateSample = const UpdateCheckResult(
        success: true,
        hasUpdate: false,
        currentVersion: AppVersionInfo.currentVersion,
        latestVersion: AppVersionInfo.currentVersion,
        releaseTitle: 'PRISM Archiver v1.1.0 (Windows · Linux · Android)',
        releaseNotes:
            '• End-to-End Version Manager & GitHub Releases Auto-Updater (SHA-256 verified)\n'
            '• Android Native PackageInstaller Session API + Play Store .aab\n'
            '• Vector Master Logo Suite & Adaptive Icons + Store Screenshots',
        releasePageUrl: AppVersionInfo.releasesWebUrl,
        publishedAt: '2027-01-01T04:00:00Z',
        platformLabel: 'Linux x64 / Windows x64 / Android',
        matchedAsset: ReleaseAssetInfo(
          name: 'PRISM-Archiver-1.1.0-linux-amd64.deb',
          downloadUrl:
              'https://github.com/MinaryHub/prism-archiver/releases/download/v1.1.0/PRISM-Archiver-1.1.0-linux-amd64.deb',
          sizeBytes: 9856614,
        ),
        checksumAsset: ReleaseAssetInfo(
          name: 'SHA256SUMS.txt',
          downloadUrl:
              'https://github.com/MinaryHub/prism-archiver/releases/download/v1.1.0/SHA256SUMS.txt',
          sizeBytes: 720,
        ),
      );

      final profiles = [
        ('desktop-1920x1080', 1280.0, 720.0, 1.5),
        ('desktop-2880x1800', 1440.0, 900.0, 2.0),
        ('android-phone-1080x1920', 360.0, 640.0, 3.0),
        ('android-tablet-1920x1200', 960.0, 600.0, 2.0),
      ];
      final shots = [
        (0, '01-create-archive.png'),
        (1, '02-browse-extract.png'),
        (2, '03-block-inspector.png'),
        (3, '04-benchmark-lab.png'),
        (4, '05-version-autoupdate.png'),
      ];

      final jobs = <_CaptureJob>[];
      for (final korean in [false, true]) {
        for (final p in profiles) {
          for (final sh in shots) {
            final langPrefix = korean ? 'ko/${p.$1}' : p.$1;
            jobs.add(_CaptureJob(
              folder: langPrefix,
              logicalW: p.$2,
              logicalH: p.$3,
              dpr: p.$4,
              korean: korean,
              shotIndex: sh.$1,
              fileName: sh.$2,
            ));
          }
        }
      }

      setState(() => _ready = true);

      for (final job in jobs) {
        setState(() {
          _activeJob = job;
          _status = 'Capturing ${job.folder}/${job.fileName}';
        });
        // Give Flutter 3 frames to lay out & paint cleanly
        for (int f = 0; f < 3; f++) {
          await WidgetsBinding.instance.endOfFrame;
        }
        await Future<void>.delayed(const Duration(milliseconds: 60));

        final boundary = _boundaryKey.currentContext?.findRenderObject()
            as RenderRepaintBoundary?;
        if (boundary == null) {
          stderr.writeln('Missing RepaintBoundary for ${job.folder}/${job.fileName}');
          continue;
        }
        final ui.Image image = await boundary.toImage(pixelRatio: job.dpr);
        final byteData = await image.toByteData(format: ui.ImageByteFormat.png);
        image.dispose();
        if (byteData == null) continue;

        final outDir = Directory('${widget.outputDir}/${job.folder}');
        await outDir.create(recursive: true);
        final outFile = File('${outDir.path}/${job.fileName}');
        await outFile.writeAsBytes(byteData.buffer.asUint8List());
        stdout.writeln('CAPTURED ${outFile.path}');
      }

      await _tmpDir?.delete(recursive: true);
      stdout.writeln('ALL_SCREENSHOTS_CAPTURED');
      exit(0);
    } catch (e, st) {
      stderr.writeln('CAPTURE_ERROR: $e\n$st');
      exit(2);
    }
  }

  Widget _buildShotBody(_CaptureJob job) {
    final s = AppStrings(job.korean);
    final wide = job.logicalW >= 840;
    final tabIdx = job.shotIndex.clamp(0, 3);

    final destinations = [
      (icon: Icons.compress_rounded, label: s.t('압축하기', 'Create')),
      (icon: Icons.unarchive_outlined, label: s.t('열기 · 풀기', 'Extract')),
      (icon: Icons.analytics_outlined, label: s.t('PRISM 인스펙터', 'Inspector')),
      (icon: Icons.speed_rounded, label: s.t('벤치마크', 'Benchmark')),
    ];

    Widget mainPage;
    switch (job.shotIndex) {
      case 0:
        mainPage = CreateArchiveTab(
          key: ValueKey('create_${job.korean}_${job.folder}'),
          s: s,
          initialInputs: _sampleInputs,
          initialResult: _createResult,
          initialEncrypt: true,
          onOpenCreatedArchive: (_, __) {},
        );
        break;
      case 1:
        mainPage = ExtractBrowseTab(
          key: ValueKey('extract_${job.korean}_${job.folder}'),
          s: s,
          inspection: _inspection,
          currentPassword: 'PrismStorePreview!2027',
          initialVerify: _verifyResult,
          onOpenArchive: (_, {password}) async {},
          onJumpToInspector: () {},
        );
        break;
      case 2:
        mainPage = BlockInspectorTab(
          key: ValueKey('inspector_${job.korean}_${job.folder}'),
          s: s,
          inspection: _inspection,
          onJumpToExtract: () {},
        );
        break;
      case 3:
        mainPage = BenchmarkLabTab(
          key: ValueKey('bench_${job.korean}_${job.folder}'),
          s: s,
          initialResult: _benchResult,
        );
        break;
      default:
        mainPage = VersionUpdateDialog(
          key: ValueKey('ver_${job.korean}_${job.folder}'),
          s: s,
          initialUpdateResult: _updateSample,
          embedded: true,
          initialTab: 0,
        );
        break;
    }

    return Scaffold(
      appBar: AppBar(
        title: Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(8),
              child: Image.asset('assets/icon/app_icon.png', width: 28, height: 28),
            ),
            const SizedBox(width: 8),
            Text(
              s.t('PRISM 압축', 'PRISM Archiver'),
              style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 17),
            ),
            if (wide) ...[
              const SizedBox(width: 10),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
                decoration: BoxDecoration(
                  color: const Color(0xFF0E7490).withValues(alpha: 0.35),
                  borderRadius: BorderRadius.circular(20),
                  border: Border.all(color: const Color(0xFF38BDF8).withValues(alpha: 0.45)),
                ),
                child: Text(
                  PrismFfi.engineVersion,
                  style: const TextStyle(fontSize: 11, color: Color(0xFFBAE6FD)),
                ),
              ),
            ],
          ],
        ),
        actions: [
          Container(
            margin: const EdgeInsets.symmetric(vertical: 10, horizontal: 4),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: const Color(0xFF1E293B),
              borderRadius: BorderRadius.circular(16),
              border: Border.all(color: const Color(0xFF38BDF8).withValues(alpha: 0.45)),
            ),
            child: const Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.verified_rounded, size: 14, color: Color(0xFF4ADE80)),
                SizedBox(width: 4),
                Text('v${AppVersionInfo.currentVersion}',
                    style: TextStyle(fontSize: 12, fontWeight: FontWeight.bold)),
              ],
            ),
          ),
          const SizedBox(width: 6),
        ],
      ),
      body: wide
          ? Row(
              children: [
                NavigationRail(
                  selectedIndex: tabIdx,
                  extended: job.logicalW >= 1100,
                  backgroundColor: const Color(0xFF0F172A),
                  onDestinationSelected: (_) {},
                  destinations: destinations
                      .map((d) => NavigationRailDestination(
                            icon: Icon(d.icon),
                            label: Text(d.label),
                          ))
                      .toList(),
                ),
                const VerticalDivider(width: 1, color: Colors.white10),
                Expanded(child: mainPage),
              ],
            )
          : mainPage,
      bottomNavigationBar: wide
          ? null
          : NavigationBar(
              selectedIndex: tabIdx,
              backgroundColor: const Color(0xFF0F172A),
              onDestinationSelected: (_) {},
              destinations: destinations
                  .map((d) => NavigationDestination(
                        icon: Icon(d.icon),
                        label: d.label,
                      ))
                  .toList(),
            ),
    );
  }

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

    final theme = ThemeData(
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
    );

    final job = _activeJob;
    return MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: theme,
      home: !_ready || job == null
          ? Scaffold(body: Center(child: Text(_status)))
          : OverflowBox(
              alignment: Alignment.topLeft,
              minWidth: 0,
              maxWidth: double.infinity,
              minHeight: 0,
              maxHeight: double.infinity,
              child: RepaintBoundary(
                key: _boundaryKey,
                child: SizedBox(
                  width: job.logicalW,
                  height: job.logicalH,
                  child: MediaQuery(
                    data: MediaQueryData(
                      size: Size(job.logicalW, job.logicalH),
                      devicePixelRatio: job.dpr,
                    ),
                    child: _buildShotBody(job),
                  ),
                ),
              ),
            ),
    );
  }
}
