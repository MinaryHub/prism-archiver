import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';
import 'prism_theme.dart';

class BenchmarkLabTab extends StatefulWidget {
  final AppStrings s;
  final BenchmarkResult? initialResult;

  const BenchmarkLabTab({super.key, required this.s, this.initialResult});

  @override
  State<BenchmarkLabTab> createState() => _BenchmarkLabTabState();
}

class _BenchmarkLabTabState extends State<BenchmarkLabTab> {
  final List<String> _customInputs = [];
  BenchmarkResult? _result;

  @override
  void initState() {
    super.initState();
    _result = widget.initialResult;
  }

  Future<void> _pickBenchFile() async {
    try {
      final files = await FilePicker.pickFiles();
      final paths = files.map((f) => f.path).whereType<String>().toList();
      if (paths.isNotEmpty) {
        setState(() {
          _customInputs
            ..clear()
            ..addAll(paths);
        });
        return;
      }
    } catch (_) {
      if (!mounted) return;
      final picked = await showBuiltInPathBrowser(
        context: context,
        s: widget.s,
        mode: BrowserPickMode.any,
      );
      if (picked != null) {
        setState(() {
          _customInputs
            ..clear()
            ..add(picked);
        });
      }
    }
  }

  Future<void> _run({required bool useBuiltInSample}) async {
    final s = widget.s;
    final inputs =
        useBuiltInSample ? const <String>[] : List<String>.from(_customInputs);
    if (!useBuiltInSample && inputs.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(s.t('파일을 먼저 선택하세요.', 'Select a file first.'))),
      );
      return;
    }

    try {
      final res = await runWithProgressDialog<BenchmarkResult>(
        context: context,
        s: s,
        title: s.t('벤치마크 실행 중', 'Running Benchmark'),
        task: () => PrismFfi.runBenchmark(inputPaths: inputs),
      );
      if (res != null && mounted) {
        setState(() => _result = res);
      }
    } on PrismFfiException catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(s.errorMessage(e.errorCode, e.message)),
            backgroundColor: Colors.red.shade800,
          ),
        );
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final s = widget.s;
    final res = _result;
    final compact = MediaQuery.of(context).size.width < 560;
    final pad = compact ? 14.0 : 24.0;

    return ListView(
      padding: EdgeInsets.all(pad),
      children: [
        // Concise Header Card
        PrismSurface(
          padding: EdgeInsets.all(compact ? 14 : 18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Icon(Icons.speed_rounded, size: 19, color: p.accent),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      s.t('엔진 성능 비교', 'Engine Benchmark'),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 16,
                        fontWeight: FontWeight.w700,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 5),
              Text(
                s.t(
                  'PRISM 프리셋(-1/-3/-9)과 표준 ZIP의 압축률 · 속도 비교',
                  'Compare PRISM (-1/-3/-9) against ZIP Deflate with bit-exact checks',
                ),
                style: TextStyle(fontSize: 12.5, color: p.textSecondary),
              ),
              const SizedBox(height: 14),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  PrismPrimaryButton(
                    onPressed: () => _run(useBuiltInSample: true),
                    icon: Icons.play_arrow_rounded,
                    label: s.t('샘플 실행', 'Run Sample'),
                    height: 38,
                  ),
                  PrismGhostButton(
                    onPressed: _pickBenchFile,
                    icon: Icons.file_open_outlined,
                    label: _customInputs.isEmpty
                        ? s.t('파일 선택', 'Pick File')
                        : s.t('선택됨 (${_customInputs.length})', 'Selected (${_customInputs.length})'),
                  ),
                  if (_customInputs.isNotEmpty)
                    PrismGhostButton(
                      onPressed: () => _run(useBuiltInSample: false),
                      icon: Icons.science_outlined,
                      label: s.t('선택 실행', 'Run Selected'),
                      tint: p.accent,
                    ),
                ],
              ),
            ],
          ),
        ),

        if (res != null) ...[
          const SizedBox(height: 14),
          Padding(
            padding: const EdgeInsets.only(left: 2, bottom: 8),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    res.sourceLabel,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                      color: p.textSecondary,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                PrismBadge(label: formatBytes(res.originalSize)),
              ],
            ),
          ),
          ...res.rows.map((row) {
            final maxRatio = res.rows
                .map((r) => r.ratio)
                .fold<double>(1.0, (a, b) => a > b ? a : b);
            final barFrac = (row.ratio / maxRatio).clamp(0.06, 1.0);
            final isPrism = row.format == 'prism';
            final barColor = isPrism
                ? (row.level == 9
                    ? const Color(0xFFA78BFA)
                    : row.level == 3
                        ? p.accent
                        : p.success)
                : p.textMuted;

            return Padding(
              padding: const EdgeInsets.only(bottom: 10),
              child: PrismSurface(
                padding: const EdgeInsets.all(14),
                borderColor:
                    isPrism && row.level == 9 ? barColor.withValues(alpha: 0.45) : p.border,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Row(
                            children: [
                              Flexible(
                                child: Text(
                                  row.label,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 14,
                                    fontWeight: FontWeight.w700,
                                    color: p.textPrimary,
                                  ),
                                ),
                              ),
                              if (row.verified) ...[
                                const SizedBox(width: 7),
                                Icon(Icons.verified_rounded,
                                    size: 14, color: p.success),
                              ],
                            ],
                          ),
                        ),
                        const SizedBox(width: 10),
                        Text(
                          '${row.ratio.toStringAsFixed(2)}×',
                          style: tabularStyle(
                            TextStyle(
                              fontSize: 16,
                              fontWeight: FontWeight.w800,
                              color: barColor,
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        Text(
                          formatBytes(row.compressedSize),
                          style: tabularStyle(
                            TextStyle(fontSize: 12.5, color: p.textSecondary),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 9),
                    ClipRRect(
                      borderRadius: BorderRadius.circular(3),
                      child: LinearProgressIndicator(
                        value: barFrac,
                        minHeight: 5,
                        color: barColor,
                        backgroundColor: p.surfaceSubtle,
                      ),
                    ),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 12,
                      runSpacing: 3,
                      children: [
                        Text(
                          '${row.bpb.toStringAsFixed(3)} bpb',
                          style: tabularStyle(
                            TextStyle(fontSize: 12, color: p.textPrimary),
                          ),
                        ),
                        Text(
                          '${s.t('압축', 'Comp')} ${row.compressMbps.toStringAsFixed(1)} MB/s',
                          style: tabularStyle(
                            TextStyle(fontSize: 12, color: p.textSecondary),
                          ),
                        ),
                        Text(
                          '${s.t('해제', 'Dec')} ${row.decompressMbps.toStringAsFixed(1)} MB/s',
                          style: tabularStyle(
                            TextStyle(fontSize: 12, color: p.textSecondary),
                          ),
                        ),
                      ],
                    ),
                    if (row.winners.isNotEmpty) ...[
                      const SizedBox(height: 4),
                      Text(
                        row.winners,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 11.5, color: p.textMuted),
                      ),
                    ],
                  ],
                ),
              ),
            );
          }),
        ],
      ],
    );
  }
}
