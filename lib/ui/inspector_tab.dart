import 'package:material_ui/material_ui.dart';

import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'prism_theme.dart';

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
    if (lower.contains('tabular') || lower.contains('column') || lower.contains('record')) {
      return const Color(0xFF38BDF8);
    }
    if (lower.contains('json') || lower.contains('skeleton')) {
      return const Color(0xFF34D399);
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
    final p = PrismPalette.of(context);
    final info = inspection;
    final width = MediaQuery.of(context).size.width;
    final compact = width < 560;
    final pad = compact ? 14.0 : 24.0;

    if (info == null) {
      return ListView(
        padding: EdgeInsets.all(pad),
        children: [
          PrismSurface(
            padding: const EdgeInsets.symmetric(vertical: 42, horizontal: 20),
            child: Column(
              children: [
                Container(
                  width: 46,
                  height: 46,
                  decoration: BoxDecoration(
                    color: p.accentSoft,
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: p.accent.withValues(alpha: 0.3)),
                  ),
                  child: Icon(Icons.analytics_outlined, size: 22, color: p.accent),
                ),
                const SizedBox(height: 14),
                Text(
                  s.t('열려 있는 PRISM 아카이브가 없습니다', 'No PRISM archive open'),
                  style: TextStyle(
                    fontSize: 15.5,
                    fontWeight: FontWeight.w700,
                    color: p.textPrimary,
                  ),
                  textAlign: TextAlign.center,
                ),
                const SizedBox(height: 4),
                Text(
                  s.t(
                    '블록별 ASTD 변환 · CM-ARC 백엔드 · BPB를 분석합니다',
                    'Inspect per-block ASTD transforms, CM-ARC backends & BPB',
                  ),
                  style: TextStyle(fontSize: 13, color: p.textSecondary),
                  textAlign: TextAlign.center,
                ),
                const SizedBox(height: 18),
                PrismPrimaryButton(
                  onPressed: onJumpToExtract,
                  icon: Icons.folder_open_rounded,
                  label: s.t('파일 열기 탭으로', 'Open Archive'),
                  height: 38,
                ),
              ],
            ),
          ),
        ],
      );
    }

    if (info.blocks.isEmpty) {
      return ListView(
        padding: EdgeInsets.all(pad),
        children: [
          PrismSurface(
            padding: const EdgeInsets.all(28),
            child: Text(
              s.t(
                '${info.format.toUpperCase()} 파일에는 PRISM 블록 정보가 없습니다. .prism 또는 .prsm 파일을 열어주세요.',
                'No PRISM block telemetry in ${info.format.toUpperCase()}. Open a .prism or .prsm archive.',
              ),
              textAlign: TextAlign.center,
              style: TextStyle(fontSize: 13.5, color: p.textSecondary),
            ),
          ),
        ],
      );
    }

    final transformCounts = <String, int>{};
    final backendCounts = <String, int>{};
    for (final b in info.blocks) {
      transformCounts[b.transform] = (transformCounts[b.transform] ?? 0) + 1;
      backendCounts[b.backend] = (backendCounts[b.backend] ?? 0) + 1;
    }

    final shortHash = info.frameHash.length > 10
        ? '${info.frameHash.substring(0, 10)}…'
        : info.frameHash;

    final kpis = [
      (s.t('압축률', 'Ratio'), '${info.ratio.toStringAsFixed(2)}×', p.accent),
      (s.t('비트 밀도', 'Density'), '${info.bpb.toStringAsFixed(3)} bpb', p.success),
      (s.t('블록 수', 'Blocks'), '${info.blocks.length}', p.textPrimary),
      (s.t('프레임 해시', 'Frame Hash'), shortHash, p.textSecondary),
    ];

    return ListView(
      padding: EdgeInsets.all(pad),
      children: [
        // 1. Clean 4-Metric KPI Strip (2x2 on narrow mobile, 4x1 on wide)
        if (width < 600)
          Column(
            children: [
              Row(
                children: [
                  Expanded(child: _KpiTile(label: kpis[0].$1, value: kpis[0].$2, color: kpis[0].$3)),
                  const SizedBox(width: 10),
                  Expanded(child: _KpiTile(label: kpis[1].$1, value: kpis[1].$2, color: kpis[1].$3)),
                ],
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  Expanded(child: _KpiTile(label: kpis[2].$1, value: kpis[2].$2, color: kpis[2].$3)),
                  const SizedBox(width: 10),
                  Expanded(child: _KpiTile(label: kpis[3].$1, value: kpis[3].$2, color: kpis[3].$3, mono: true)),
                ],
              ),
            ],
          )
        else
          Row(
            children: [
              for (int i = 0; i < kpis.length; i++) ...[
                if (i > 0) const SizedBox(width: 10),
                Expanded(
                  child: _KpiTile(
                    label: kpis[i].$1,
                    value: kpis[i].$2,
                    color: kpis[i].$3,
                    mono: i == 3,
                  ),
                ),
              ],
            ],
          ),
        const SizedBox(height: 12),

        // 2. Slim Pipeline Distribution Strip
        PrismSurface(
          padding: const EdgeInsets.all(14),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(
                'ASTD',
                style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: p.textMuted),
              ),
              ...transformCounts.entries.map(
                (e) => PrismBadge(
                  label: '${e.key} ×${e.value}',
                  color: _transformColor(e.key),
                ),
              ),
              const SizedBox(width: 6),
              Text(
                'Entropy',
                style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w700, color: p.textMuted),
              ),
              ...backendCounts.entries.map(
                (e) => PrismBadge(label: '${e.key} ×${e.value}'),
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),

        // 3. Minimal Block Rows
        ...info.blocks.map((b) {
          final color = _transformColor(b.transform);
          final bpbFrac = (b.bpb / 8.0).clamp(0.025, 1.0);
          return Padding(
            padding: const EdgeInsets.only(bottom: 10),
            child: PrismSurface(
              padding: const EdgeInsets.all(14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      PrismBadge(label: '#${b.index}', color: color),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          '${b.transform} → ${b.backend}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                            color: p.textPrimary,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Text(
                        '${b.bpb.toStringAsFixed(3)} bpb',
                        style: tabularStyle(
                          TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w700,
                            color: p.textPrimary,
                          ),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 9),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(3),
                    child: LinearProgressIndicator(
                      value: bpbFrac,
                      minHeight: 4,
                      color: color,
                      backgroundColor: p.surfaceSubtle,
                    ),
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 12,
                    runSpacing: 4,
                    children: [
                      Text(
                        '${formatBytes(b.rawSize)} → ${formatBytes(b.compressedSize)}',
                        style: tabularStyle(
                          TextStyle(fontSize: 12, color: p.textSecondary),
                        ),
                      ),
                      Text(
                        'Streams ${b.streams}',
                        style: tabularStyle(
                          TextStyle(fontSize: 12, color: p.textMuted),
                        ),
                      ),
                      Text(
                        'CRC ${b.crc32}',
                        style: tabularStyle(
                          TextStyle(
                            fontSize: 11.5,
                            color: p.textMuted,
                            fontFamily: 'monospace',
                          ),
                        ),
                      ),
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

class _KpiTile extends StatelessWidget {
  final String label;
  final String value;
  final Color color;
  final bool mono;

  const _KpiTile({
    required this.label,
    required this.value,
    required this.color,
    this.mono = false,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    return PrismSurface(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w500, color: p.textMuted),
          ),
          const SizedBox(height: 4),
          Text(
            value,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: tabularStyle(
              TextStyle(
                fontSize: mono ? 14 : 18,
                fontWeight: FontWeight.w700,
                color: color,
                fontFamily: mono ? 'monospace' : null,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
