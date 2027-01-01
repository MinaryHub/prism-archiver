import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';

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
    final inputs = useBuiltInSample ? const <String>[] : List<String>.from(_customInputs);
    if (!useBuiltInSample && inputs.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(s.t('벤치마크할 파일을 먼저 선택하세요.', 'Select a file first.'))),
      );
      return;
    }

    try {
      final res = await runWithProgressDialog<BenchmarkResult>(
        context: context,
        s: s,
        title: s.t('PRISM vs ZIP 벤치마크 실행 중', 'Running PRISM vs ZIP Benchmark'),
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
    final s = widget.s;
    final theme = Theme.of(context);
    final res = _result;

    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Icon(Icons.speed_rounded, color: Color(0xFF4ADE80)),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        s.t('PRISM vs ZIP 실시간 압축 성능 비교', 'PRISM vs ZIP Live Benchmark Lab'),
                        style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                Text(
                  s.t(
                    'PRISM -1 (Fast), PRISM -3 (Balanced), PRISM -9 (Ultra)와 표준 ZIP(Deflate -6)의 압축률·BPB·속도 및 100% 비트 일치 복원 여부를 즉시 비교합니다.',
                    'Compare compression ratio, BPB, throughput, and 100% lossless verification across PRISM -1/-3/-9 vs standard ZIP Deflate.',
                  ),
                  style: const TextStyle(color: Colors.white70, fontSize: 13),
                ),
                const SizedBox(height: 14),
                Wrap(
                  spacing: 10,
                  runSpacing: 10,
                  children: [
                    FilledButton.icon(
                      onPressed: () => _run(useBuiltInSample: true),
                      icon: const Icon(Icons.play_arrow_rounded),
                      label: Text(
                        s.t('내장 혼합 샘플로 바로 비교 (JSON+CSV+Float32)', 'Run Built-in Mixed Sample'),
                      ),
                    ),
                    OutlinedButton.icon(
                      onPressed: _pickBenchFile,
                      icon: const Icon(Icons.file_open_outlined, size: 18),
                      label: Text(
                        _customInputs.isEmpty
                            ? s.t('내 파일 선택', 'Choose Custom File')
                            : s.t('선택됨 (${_customInputs.length})', 'Selected (${_customInputs.length})'),
                      ),
                    ),
                    if (_customInputs.isNotEmpty)
                      FilledButton.tonalIcon(
                        onPressed: () => _run(useBuiltInSample: false),
                        icon: const Icon(Icons.science_outlined, size: 18),
                        label: Text(s.t('선택 파일 벤치마크 실행', 'Benchmark Selected')),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ),
        if (res != null) ...[
          const SizedBox(height: 16),
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    '${res.sourceLabel}  (${formatBytes(res.originalSize)})',
                    style: theme.textTheme.titleSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 14),
                  ...res.rows.map((row) {
                    final maxRatio = res.rows
                        .map((r) => r.ratio)
                        .fold<double>(1.0, (a, b) => a > b ? a : b);
                    final barFrac = (row.ratio / maxRatio).clamp(0.05, 1.0);
                    final isPrism = row.format == 'prism';
                    final barColor = isPrism
                        ? (row.level == 9
                            ? const Color(0xFFA78BFA)
                            : row.level == 3
                                ? const Color(0xFF38BDF8)
                                : const Color(0xFF4ADE80))
                        : const Color(0xFF94A3B8);

                    return Container(
                      margin: const EdgeInsets.only(bottom: 12),
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(
                          color: isPrism
                              ? barColor.withValues(alpha: 0.45)
                              : Colors.white12,
                        ),
                        color: Colors.white.withValues(alpha: 0.025),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              Expanded(
                                child: Text(
                                  row.label,
                                  style: const TextStyle(fontWeight: FontWeight.bold),
                                ),
                              ),
                              if (row.verified)
                                const Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Icon(Icons.verified, size: 15, color: Color(0xFF4ADE80)),
                                    SizedBox(width: 4),
                                    Text('100% Bit-Exact',
                                        style: TextStyle(fontSize: 11, color: Color(0xFF4ADE80))),
                                  ],
                                ),
                            ],
                          ),
                          const SizedBox(height: 8),
                          ClipRRect(
                            borderRadius: BorderRadius.circular(5),
                            child: LinearProgressIndicator(
                              value: barFrac,
                              minHeight: 10,
                              color: barColor,
                              backgroundColor: Colors.white10,
                            ),
                          ),
                          const SizedBox(height: 8),
                          Wrap(
                            spacing: 14,
                            runSpacing: 4,
                            children: [
                              Text(
                                '${formatBytes(row.compressedSize)} (${row.ratio.toStringAsFixed(2)}x)',
                                style: TextStyle(fontWeight: FontWeight.bold, color: barColor),
                              ),
                              Text('${row.bpb.toStringAsFixed(3)} bpb',
                                  style: const TextStyle(fontSize: 12)),
                              Text(
                                'Comp: ${row.compressMbps.toStringAsFixed(1)} MB/s',
                                style: const TextStyle(fontSize: 12, color: Colors.white70),
                              ),
                              Text(
                                'Dec: ${row.decompressMbps.toStringAsFixed(1)} MB/s',
                                style: const TextStyle(fontSize: 12, color: Colors.white70),
                              ),
                            ],
                          ),
                          if (row.winners.isNotEmpty) ...[
                            const SizedBox(height: 4),
                            Text(
                              row.winners,
                              style: const TextStyle(fontSize: 11, color: Colors.white54),
                            ),
                          ],
                        ],
                      ),
                    );
                  }),
                ],
              ),
            ),
          ),
        ],
      ],
    );
  }
}
