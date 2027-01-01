import 'package:material_ui/material_ui.dart';

import '../l10n/strings.dart';
import '../models/archive_models.dart';

class BlockInspectorTab extends StatelessWidget {
  final AppStrings s;
  final ArchiveInspection? inspection;
  final VoidCallback onJumpToExtract;

  const BlockInspectorTab({
    super.key,
    required this.s,
    required this.inspection,
    required this.onJumpToExtract,
  });

  Color _transformColor(String name) {
    final lower = name.toLowerCase();
    if (lower.contains('tabular') || lower.contains('column')) {
      return const Color(0xFF38BDF8);
    }
    if (lower.contains('json') || lower.contains('skeleton')) {
      return const Color(0xFF4ADE80);
    }
    if (lower.contains('float') || lower.contains('stride') || lower.contains('bcj')) {
      return const Color(0xFFFBBF24);
    }
    if (lower.contains('bwt') || lower.contains('lex')) {
      return const Color(0xFFA78BFA);
    }
    return const Color(0xFF94A3B8);
  }

  @override
  Widget build(BuildContext context) {
    final info = inspection;
    final theme = Theme.of(context);

    if (info == null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.analytics_outlined, size: 52, color: Color(0xFFA78BFA)),
              const SizedBox(height: 12),
              Text(
                s.t('분석할 PRISM 아카이브를 먼저 열어주세요', 'Open a PRISM archive to inspect blocks'),
                style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 8),
              Text(
                s.t(
                  'PRISM 엔진이 자동으로 선택한 구조 변환(ASTD), 엔트로피 백엔드(CM-ARC / LZ-rANS), 블록별 BPB 및 CRC32를 시각화합니다.',
                  'Visualizes PRISM ASTD structural transforms, entropy backends (CM-ARC / LZ-rANS), per-block BPB, and CRC32.',
                ),
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white60),
              ),
              const SizedBox(height: 16),
              FilledButton.icon(
                onPressed: onJumpToExtract,
                icon: const Icon(Icons.folder_open),
                label: Text(s.t('열기 및 풀기 탭으로 이동', 'Go to Browse & Extract')),
              ),
            ],
          ),
        ),
      );
    }

    if (info.blocks.isEmpty) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Text(
            s.t(
              '현재 열려 있는 파일(${info.format.toUpperCase()})에는 PRISM 블록 텔레메트리가 없습니다.\n.prism 또는 .prsm 파일을 열어 블록 구조를 확인하세요.',
              'The currently open ${info.format.toUpperCase()} archive does not contain PRISM block telemetry.\nOpen a .prism or .prsm file.',
            ),
            textAlign: TextAlign.center,
            style: const TextStyle(color: Colors.white70),
          ),
        ),
      );
    }

    final transformCounts = <String, int>{};
    final backendCounts = <String, int>{};
    for (final b in info.blocks) {
      transformCounts[b.transform] = (transformCounts[b.transform] ?? 0) + 1;
      backendCounts[b.backend] = (backendCounts[b.backend] ?? 0) + 1;
    }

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
                    const Icon(Icons.memory_rounded, color: Color(0xFF38BDF8)),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        s.t('PRISM 프레임 & 블록 텔레메트리', 'PRISM Frame & Block Telemetry'),
                        style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                      ),
                    ),
                    Chip(label: Text('${info.blocks.length} blocks')),
                  ],
                ),
                const SizedBox(height: 10),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    Chip(label: Text('Hash: ${info.frameHash}')),
                    Chip(label: Text('Level: -${info.level}')),
                    Chip(label: Text('Ratio: ${info.ratio.toStringAsFixed(3)}x')),
                    Chip(label: Text('Avg: ${info.bpb.toStringAsFixed(3)} bpb')),
                  ],
                ),
                const SizedBox(height: 12),
                Text(
                  s.t('우승 구조 변환 (ASTD Transforms)', 'Winning Structural Transforms'),
                  style: theme.textTheme.labelMedium?.copyWith(color: Colors.white70),
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: transformCounts.entries.map((e) {
                    final color = _transformColor(e.key);
                    return Chip(
                      backgroundColor: color.withValues(alpha: 0.16),
                      side: BorderSide(color: color.withValues(alpha: 0.5)),
                      label: Text('${e.key} × ${e.value}', style: const TextStyle(fontSize: 12)),
                    );
                  }).toList(),
                ),
                const SizedBox(height: 10),
                Text(
                  s.t('우승 엔트로피 백엔드 (Entropy Backends)', 'Winning Entropy Backends'),
                  style: theme.textTheme.labelMedium?.copyWith(color: Colors.white70),
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: backendCounts.entries.map((e) {
                    return Chip(
                      label: Text('${e.key} × ${e.value}', style: const TextStyle(fontSize: 12)),
                    );
                  }).toList(),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 12),
        ...info.blocks.map((b) {
          final color = _transformColor(b.transform);
          final bpbFrac = (b.bpb / 8.0).clamp(0.02, 1.0);
          return Card(
            margin: const EdgeInsets.only(bottom: 10),
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                        decoration: BoxDecoration(
                          color: color.withValues(alpha: 0.2),
                          borderRadius: BorderRadius.circular(6),
                        ),
                        child: Text(
                          'Block #${b.index}',
                          style: TextStyle(
                            fontWeight: FontWeight.bold,
                            fontSize: 12,
                            color: color,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          b.entryName ?? '',
                          style: const TextStyle(fontSize: 12, color: Colors.white70),
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      Text(
                        '${b.bpb.toStringAsFixed(3)} bpb',
                        style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 13),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(4),
                    child: LinearProgressIndicator(
                      value: bpbFrac,
                      minHeight: 7,
                      color: color,
                      backgroundColor: Colors.white10,
                    ),
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 12,
                    runSpacing: 4,
                    children: [
                      Text('Transform: ${b.transform}', style: const TextStyle(fontSize: 12)),
                      Text('Backend: ${b.backend}', style: const TextStyle(fontSize: 12)),
                      Text(
                        '${formatBytes(b.rawSize)} → ${formatBytes(b.compressedSize)}',
                        style: const TextStyle(fontSize: 12, color: Colors.white70),
                      ),
                      Text('Streams: ${b.streams}', style: const TextStyle(fontSize: 12, color: Colors.white60)),
                      Text('CRC32: ${b.crc32}', style: const TextStyle(fontSize: 12, color: Colors.white60)),
                    ],
                  ),
                ],
              ),
            ),
          );
        }),
      ],
    );
  }
}
