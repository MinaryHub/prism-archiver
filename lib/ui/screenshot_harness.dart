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
import 'prism_theme.dart';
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
  final bool darkMode;

  const _CaptureJob({
    required this.folder,
    required this.logicalW,
    required this.logicalH,
    required this.dpr,
    required this.korean,
    required this.shotIndex,
    required this.fileName,
    this.darkMode = true,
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
  Directory? _tmpDir;

  _CaptureJob? _activeJob;
  String _status = 'Initializing real Rust PRISM FFI dataset...';

  @override
  void initState() {
    super.initState();
    _prepareAndCapture();
  }

  UpdateCheckResult _buildUpdateSample(bool korean) {
    return UpdateCheckResult(
      success: true,
      hasUpdate: false,
      currentVersion: AppVersionInfo.currentVersion,
      latestVersion: AppVersionInfo.currentVersion,
      releaseTitle: 'PRISM Archiver v1.2.0 (Windows · Linux · Android)',
      releaseNotes: korean
          ? '• 옵시디언 다크 & 알라바스터 라이트 미니멀 UI 개편\n'
              '• 플로팅 세그먼트 내비게이션 및 중앙 집중형 워크스페이스\n'
              '• SHA-256 무결성 검증 자동 업데이트 & Google Play .aab 지원'
          : '• Minimalist Obsidian Dark & Alabaster Light UI redesign\n'
              '• Floating segmented pill navigation & centered 840px workspace\n'
              '• SHA-256 verified auto-updater & Google Play .aab pipeline',
      releasePageUrl: AppVersionInfo.releasesWebUrl,
      publishedAt: '2027-01-01T05:00:00Z',
      platformLabel: 'Linux x64 / Windows x64 / Android',
      matchedAsset: const ReleaseAssetInfo(
        name: 'PRISM-Archiver-1.2.0-linux-amd64.deb',
        downloadUrl:
            'https://github.com/MinaryHub/prism-archiver/releases/download/v1.2.0/PRISM-Archiver-1.2.0-linux-amd64.deb',
        sizeBytes: 9856614,
      ),
      checksumAsset: const ReleaseAssetInfo(
        name: 'SHA256SUMS.txt',
        downloadUrl:
            'https://github.com/MinaryHub/prism-archiver/releases/download/v1.2.0/SHA256SUMS.txt',
        sizeBytes: 748,
      ),
    );
  }

  Future<void> _prepareAndCapture() async {
    try {
      final tmp = Directory('${Directory.systemTemp.path}/PRISM_Studio');
      if (await tmp.exists()) {
        await tmp.delete(recursive: true);
      }
      await tmp.create(recursive: true);
      _tmpDir = tmp;
      final proj = Directory('${tmp.path}/PRISM_Dataset');
      await Directory('${proj.path}/telemetry').create(recursive: true);
      await Directory('${proj.path}/docs').create(recursive: true);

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

      final archivePath = '${tmp.path}/PRISM_Dataset_v1.2.0.prism';
      _sampleInputs = [jsonFile.path, mdFile.path];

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

      final profiles = [
        ('desktop-1920x1080', 1280.0, 720.0, 1.5),
        ('desktop-2880x1800', 1440.0, 900.0, 2.0),
        ('android-phone-1080x1920', 360.0, 640.0, 3.0),
        ('android-tablet-1920x1200', 1200.0, 750.0, 1.6),
      ];
      final shots = [
        (0, '01-create-archive.png', true),
        (1, '02-browse-extract.png', true),
        (2, '03-block-inspector.png', true),
        (3, '04-benchmark-lab.png', true),
        (4, '05-version-autoupdate.png', true),
        (5, '06-light-theme.png', false),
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
              darkMode: sh.$3,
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

  Widget _buildShotShell(_CaptureJob job) {
    final p = job.darkMode ? PrismPalette.dark : PrismPalette.light;
    final s = AppStrings(job.korean);
    final desktopNav = job.logicalW >= 760;
    final showSubtitle = job.logicalW >= 430;
    final tabIdx = (job.shotIndex >= 0 && job.shotIndex <= 3) ? job.shotIndex : 0;
    final isVersionShot = job.shotIndex == 4;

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

    Widget mainPage;
    switch (job.shotIndex) {
      case 0:
      case 5:
        mainPage = CreateArchiveTab(
          key: ValueKey('create_${job.shotIndex}_${job.korean}_${job.folder}'),
          s: s,
          initialInputs: _sampleInputs,
          initialResult: _createResult,
          initialEncrypt: false,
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
          initialUpdateResult: _buildUpdateSample(job.korean),
          embedded: true,
          initialTab: 0,
        );
        break;
    }

    return Scaffold(
      backgroundColor: p.bg,
      body: Column(
        children: [
          Container(
            height: 56,
            padding: EdgeInsets.symmetric(horizontal: desktopNav ? 20 : 14),
            decoration: BoxDecoration(
              color: p.headerBg,
              border: Border(bottom: BorderSide(color: p.border, width: 1)),
            ),
            child: Row(
              children: [
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    ClipRRect(
                      borderRadius: BorderRadius.circular(7),
                      child: Image.asset('assets/icon/app_icon.png', width: 26, height: 26),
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
                if (desktopNav)
                  Expanded(
                    child: Center(
                      child: PrismSegmentedPills<int>(
                        options: navOptions,
                        value: tabIdx,
                        onChanged: (_) {},
                        compact: job.logicalW < 920,
                      ),
                    ),
                  )
                else
                  const Spacer(),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Container(
                      height: 30,
                      padding: const EdgeInsets.symmetric(horizontal: 9),
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: isVersionShot ? p.accentSoft : p.surfaceSubtle,
                        borderRadius: BorderRadius.circular(8),
                        border: Border.all(
                          color: isVersionShot
                              ? p.accent.withValues(alpha: 0.5)
                              : p.border,
                        ),
                      ),
                      child: Text(
                        'v${AppVersionInfo.currentVersion}',
                        style: tabularStyle(
                          TextStyle(
                            fontSize: 12,
                            fontWeight: FontWeight.w600,
                            color: isVersionShot ? p.accent : p.textPrimary,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Container(
                      width: 30,
                      height: 30,
                      decoration: BoxDecoration(
                        color: p.surfaceSubtle,
                        borderRadius: BorderRadius.circular(8),
                        border: Border.all(color: p.border),
                      ),
                      child: Icon(
                        job.darkMode
                            ? Icons.light_mode_outlined
                            : Icons.dark_mode_outlined,
                        size: 15,
                        color: p.textSecondary,
                      ),
                    ),
                    const SizedBox(width: 6),
                    Container(
                      height: 30,
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: p.surfaceSubtle,
                        borderRadius: BorderRadius.circular(8),
                        border: Border.all(color: p.border),
                      ),
                      child: Text(
                        job.korean ? 'KO' : 'EN',
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w700,
                          color: p.textSecondary,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          Expanded(
            child: Align(
              alignment: Alignment.topCenter,
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 840),
                child: mainPage,
              ),
            ),
          ),
          if (!desktopNav)
            Container(
              height: 58,
              decoration: BoxDecoration(
                color: p.surface,
                border: Border(top: BorderSide(color: p.border, width: 1)),
              ),
              child: Row(
                children: navOptions.map((opt) {
                  final active = tabIdx == opt.value;
                  return Expanded(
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
                            Icon(opt.icon,
                                size: 20,
                                color: active ? p.accent : p.textMuted),
                            const SizedBox(height: 3),
                            Text(
                              opt.label,
                              style: TextStyle(
                                fontSize: 11,
                                fontWeight:
                                    active ? FontWeight.w600 : FontWeight.w500,
                                color: active ? p.textPrimary : p.textMuted,
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                  );
                }).toList(),
              ),
            ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final job = _activeJob;
    final isDark = job?.darkMode ?? true;
    final palette = isDark ? PrismPalette.dark : PrismPalette.light;
    return PrismThemeScope(
      palette: palette,
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: PrismPalette.buildThemeData(isDark),
        themeAnimationDuration: Duration.zero,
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
                      child: _buildShotShell(job),
                    ),
                  ),
                ),
              ),
      ),
    );
  }
}
