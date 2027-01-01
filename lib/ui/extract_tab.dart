import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';
import 'prism_theme.dart';

class ExtractBrowseTab extends StatefulWidget {
  final AppStrings s;
  final ArchiveInspection? inspection;
  final String? currentPassword;
  final Future<void> Function(String path, {String? password}) onOpenArchive;
  final VoidCallback onJumpToInspector;
  final VerifyResult? initialVerify;

  const ExtractBrowseTab({
    super.key,
    required this.s,
    required this.inspection,
    required this.currentPassword,
    required this.onOpenArchive,
    required this.onJumpToInspector,
    this.initialVerify,
  });

  @override
  State<ExtractBrowseTab> createState() => _ExtractBrowseTabState();
}

class _ExtractBrowseTabState extends State<ExtractBrowseTab> {
  final TextEditingController _searchCtrl = TextEditingController();
  final TextEditingController _destDirCtrl = TextEditingController();
  final Set<String> _selected = {};
  ExtractResult? _lastExtract;
  VerifyResult? _lastVerify;

  @override
  void initState() {
    super.initState();
    _lastVerify = widget.initialVerify;
    _initDefaultDest();
  }

  Future<void> _initDefaultDest() async {
    final dir = await getDefaultWorkingDirectory();
    if (!mounted || _destDirCtrl.text.isNotEmpty) return;
    setState(() {
      _destDirCtrl.text = '$dir${Platform.pathSeparator}prism_extracted';
    });
  }

  @override
  void didUpdateWidget(covariant ExtractBrowseTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.inspection?.archivePath != widget.inspection?.archivePath) {
      _selected.clear();
      _lastVerify = widget.initialVerify;
      _lastExtract = null;
      final arch = widget.inspection?.archivePath;
      if (arch != null && !Platform.isAndroid) {
        final f = File(arch);
        final sep = Platform.pathSeparator;
        final stem = f.path
            .split(sep)
            .last
            .replaceAll(RegExp(r'\.(prism|prsm|zip)$', caseSensitive: false), '');
        _destDirCtrl.text = '${f.parent.path}$sep${stem}_extracted';
      }
    }
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    _destDirCtrl.dispose();
    super.dispose();
  }

  Future<void> _pickArchiveFile() async {
    try {
      final file = await FilePicker.pickFile(
        type: FileType.custom,
        allowedExtensions: ['prism', 'prsm', 'zip'],
      );
      final path = file?.path;
      if (path != null) {
        await widget.onOpenArchive(path);
        return;
      }
    } catch (_) {
      if (!mounted) return;
      final picked = await showBuiltInPathBrowser(
        context: context,
        s: widget.s,
        mode: BrowserPickMode.file,
        allowedExtensions: ['prism', 'prsm', 'zip'],
      );
      if (picked != null) await widget.onOpenArchive(picked);
    }
  }

  Future<void> _pickViaBuiltIn() async {
    final picked = await showBuiltInPathBrowser(
      context: context,
      s: widget.s,
      mode: BrowserPickMode.file,
      allowedExtensions: ['prism', 'prsm', 'zip'],
    );
    if (picked != null) await widget.onOpenArchive(picked);
  }

  Future<void> _pickDestDir() async {
    try {
      // ignore: deprecated_member_use
      final dir = await FilePicker.getDirectoryPath();
      if (dir != null) {
        setState(() => _destDirCtrl.text = dir);
        return;
      }
    } catch (_) {}
    if (!mounted) return;
    final picked = await showBuiltInPathBrowser(
      context: context,
      s: widget.s,
      mode: BrowserPickMode.directory,
    );
    if (picked != null) setState(() => _destDirCtrl.text = picked);
  }

  Future<void> _verifyCurrent() async {
    final info = widget.inspection;
    if (info == null) return;
    final s = widget.s;
    try {
      final res = await runWithProgressDialog<VerifyResult>(
        context: context,
        s: s,
        title: s.t('무결성 검사', 'Verifying'),
        task: () => PrismFfi.verifyArchive(
          archivePath: info.archivePath,
          password: widget.currentPassword,
        ),
      );
      if (res != null && mounted) {
        setState(() => _lastVerify = res);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              s.t(
                '무결성 통과 · ${res.verifiedFiles}개 파일',
                'Integrity verified · ${res.verifiedFiles} files',
              ),
            ),
          ),
        );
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

  Future<void> _extract({required bool selectedOnly}) async {
    final info = widget.inspection;
    if (info == null) return;
    final s = widget.s;
    if (selectedOnly && _selected.isEmpty) return;

    String dest = _destDirCtrl.text.trim();
    if (dest.isEmpty) {
      final base = await getDefaultWorkingDirectory();
      dest = '$base${Platform.pathSeparator}prism_extracted';
      _destDirCtrl.text = dest;
    }
    if (!mounted) return;
    try {
      final res = await runWithProgressDialog<ExtractResult>(
        context: context,
        s: s,
        title: selectedOnly
            ? s.t('선택 항목 풀기', 'Extracting Selected')
            : s.t('압축 풀기', 'Extracting'),
        task: () => PrismFfi.extractArchive(
          archivePath: info.archivePath,
          outputDir: dest,
          password: widget.currentPassword,
          selectedEntries: selectedOnly ? _selected.toList() : null,
        ),
      );
      if (res != null && mounted) {
        setState(() => _lastExtract = res);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              s.t(
                '해제 완료 · ${res.extractedFiles}개 파일 (${formatBytes(res.extractedBytes)})',
                'Extracted · ${res.extractedFiles} files (${formatBytes(res.extractedBytes)})',
              ),
            ),
          ),
        );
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
    final info = widget.inspection;
    final compact = MediaQuery.of(context).size.width < 560;
    final pad = compact ? 14.0 : 24.0;
    final query = _searchCtrl.text.trim().toLowerCase();

    final filtered = info == null
        ? const <ArchiveEntryInfo>[]
        : info.entries
            .where((e) => query.isEmpty || e.path.toLowerCase().contains(query))
            .toList();

    if (info == null) {
      return ListView(
        padding: EdgeInsets.all(pad),
        children: [
          PrismSurface(
            padding: EdgeInsets.symmetric(
              vertical: compact ? 34 : 48,
              horizontal: 20,
            ),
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
                  child: Icon(Icons.unarchive_outlined, size: 22, color: p.accent),
                ),
                const SizedBox(height: 14),
                Text(
                  s.t('압축 파일 열기', 'Open Archive'),
                  style: TextStyle(
                    fontSize: 16,
                    fontWeight: FontWeight.w700,
                    color: p.textPrimary,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  s.t(
                    '.prism · .prsm · .zip 탐색 및 무손실 풀기',
                    'Browse, verify & extract .prism · .prsm · .zip',
                  ),
                  style: TextStyle(fontSize: 13, color: p.textSecondary),
                ),
                const SizedBox(height: 18),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  alignment: WrapAlignment.center,
                  children: [
                    PrismPrimaryButton(
                      onPressed: _pickArchiveFile,
                      icon: Icons.folder_open_rounded,
                      label: s.t('파일 선택', 'Choose File'),
                      height: 38,
                    ),
                    PrismGhostButton(
                      onPressed: _pickViaBuiltIn,
                      icon: Icons.explore_outlined,
                      label: s.t('탐색기', 'Browser'),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      );
    }

    final fileName = info.archivePath.split(Platform.pathSeparator).last;

    return ListView(
      padding: EdgeInsets.all(pad),
      children: [
        // 1. Archive Header Strip
        PrismSurface(
          padding: EdgeInsets.all(compact ? 14 : 16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      fileName,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 15.5,
                        fontWeight: FontWeight.w700,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  PrismGhostButton(
                    onPressed: _pickArchiveFile,
                    icon: Icons.swap_horiz_rounded,
                    label: s.t('변경', 'Open'),
                    height: 32,
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Wrap(
                spacing: 6,
                runSpacing: 6,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  PrismBadge(label: info.format.toUpperCase(), color: p.accent),
                  if (info.solid) PrismBadge(label: s.t('솔리드', 'Solid')),
                  if (info.encrypted)
                    PrismBadge(
                      icon: Icons.lock_rounded,
                      label: 'AES-256',
                      color: p.success,
                    ),
                  PrismBadge(
                    label: '${info.ratio.toStringAsFixed(2)}× · ${info.bpb.toStringAsFixed(2)} bpb',
                  ),
                  if (_lastVerify != null)
                    PrismBadge(
                      icon: Icons.verified_rounded,
                      label: s.t('무결성 확인', 'Verified'),
                      color: p.success,
                    ),
                ],
              ),
              const SizedBox(height: 10),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    '${info.fileCount} files · ${formatBytes(info.originalSize)} → ${formatBytes(info.compressedSize)}',
                    style: tabularStyle(
                      TextStyle(fontSize: 12.5, color: p.textSecondary),
                    ),
                  ),
                  const SizedBox(width: 4),
                  PrismGhostButton(
                    onPressed: _verifyCurrent,
                    icon: Icons.verified_user_outlined,
                    label: s.t('무결성 검사', 'Verify'),
                    height: 30,
                  ),
                  if (info.blocks.isNotEmpty)
                    PrismGhostButton(
                      onPressed: widget.onJumpToInspector,
                      icon: Icons.analytics_outlined,
                      label: s.t('블록 보기', 'Blocks'),
                      height: 30,
                    ),
                ],
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),

        // 2. Finder-Style Entry List
        PrismSurface(
          padding: const EdgeInsets.all(14),
          child: Column(
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _searchCtrl,
                      onChanged: (_) => setState(() {}),
                      style: TextStyle(fontSize: 13, color: p.textPrimary),
                      decoration: InputDecoration(
                        prefixIcon: Icon(Icons.search_rounded, size: 17, color: p.textMuted),
                        hintText: s.t('파일 검색...', 'Filter entries...'),
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  PrismGhostButton(
                    height: 36,
                    onPressed: () {
                      setState(() {
                        if (_selected.length == filtered.length && filtered.isNotEmpty) {
                          _selected.clear();
                        } else {
                          _selected
                            ..clear()
                            ..addAll(filtered.map((e) => e.path));
                        }
                      });
                    },
                    label: _selected.length == filtered.length && filtered.isNotEmpty
                        ? s.t('해제', 'None')
                        : s.t('전체 선택', 'Select All'),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Container(
                constraints: const BoxConstraints(maxHeight: 280),
                decoration: BoxDecoration(
                  color: p.surfaceSubtle,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: p.border),
                ),
                child: ListView.separated(
                  shrinkWrap: true,
                  itemCount: filtered.length,
                  separatorBuilder: (_, __) => Divider(height: 1, color: p.border),
                  itemBuilder: (_, idx) {
                    final e = filtered[idx];
                    final checked = _selected.contains(e.path);
                    return InkWell(
                      onTap: () {
                        setState(() {
                          if (checked) {
                            _selected.remove(e.path);
                          } else {
                            _selected.add(e.path);
                          }
                        });
                      },
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
                        child: Row(
                          children: [
                            SizedBox(
                              width: 22,
                              height: 22,
                              child: Checkbox(
                                value: checked,
                                materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
                                onChanged: (v) {
                                  setState(() {
                                    if (v == true) {
                                      _selected.add(e.path);
                                    } else {
                                      _selected.remove(e.path);
                                    }
                                  });
                                },
                              ),
                            ),
                            const SizedBox(width: 8),
                            Icon(
                              e.isDir
                                  ? Icons.folder_rounded
                                  : Icons.insert_drive_file_outlined,
                              size: 16,
                              color: e.isDir ? p.accent : p.textSecondary,
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                e.path,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13,
                                  color: p.textPrimary,
                                  fontWeight: e.isDir ? FontWeight.w600 : FontWeight.w400,
                                ),
                              ),
                            ),
                            const SizedBox(width: 10),
                            Text(
                              e.isDir ? '—' : formatBytes(e.size),
                              style: tabularStyle(
                                TextStyle(fontSize: 12, color: p.textSecondary),
                              ),
                            ),
                            if (!compact && !e.isDir) ...[
                              const SizedBox(width: 12),
                              Text(
                                e.crcHex,
                                style: tabularStyle(
                                  TextStyle(
                                    fontSize: 11,
                                    color: p.textMuted,
                                    fontFamily: 'monospace',
                                  ),
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    );
                  },
                ),
              ),
            ],
          ),
        ),
        const SizedBox(height: 12),

        // 3. Extract Destination & Action Dock
        PrismSurface(
          padding: EdgeInsets.all(compact ? 14 : 16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _destDirCtrl,
                      style: TextStyle(fontSize: 13, color: p.textPrimary),
                      decoration: InputDecoration(
                        hintText: s.t('압축 해제 폴더', 'Destination folder'),
                        prefixIcon: IconButton(
                          icon: Icon(Icons.folder_open_rounded,
                              size: 17, color: p.textSecondary),
                          onPressed: _pickDestDir,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  PrismPrimaryButton(
                    onPressed: () => _extract(selectedOnly: false),
                    icon: Icons.unarchive_rounded,
                    label: s.t('전체 풀기', 'Extract All'),
                    height: 40,
                  ),
                  if (info.format != 'prsm')
                    PrismGhostButton(
                      onPressed: _selected.isEmpty
                          ? null
                          : () => _extract(selectedOnly: true),
                      icon: Icons.checklist_rounded,
                      label: s.t(
                        '선택 풀기 (${_selected.length})',
                        'Extract (${_selected.length})',
                      ),
                      height: 40,
                    ),
                ],
              ),
              if (_lastExtract != null) ...[
                const SizedBox(height: 12),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                  decoration: BoxDecoration(
                    color: p.successSoft,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: p.success.withValues(alpha: 0.35)),
                  ),
                  child: Row(
                    children: [
                      Icon(Icons.check_circle_rounded, size: 17, color: p.success),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          '${_lastExtract!.extractedFiles} files · ${formatBytes(_lastExtract!.extractedBytes)} · ${_lastExtract!.speedMbps.toStringAsFixed(1)} MB/s',
                          style: tabularStyle(
                            TextStyle(fontSize: 12.5, color: p.textPrimary),
                          ),
                        ),
                      ),
                      if (_lastExtract!.extractedPaths.isNotEmpty)
                        IconButton(
                          visualDensity: VisualDensity.compact,
                          icon: Icon(Icons.share_outlined, size: 17, color: p.textPrimary),
                          onPressed: () async {
                            final files = _lastExtract!.extractedPaths
                                .take(10)
                                .map((fp) => XFile(fp))
                                .toList();
                            try {
                              await SharePlus.instance.share(ShareParams(files: files));
                            } catch (_) {}
                          },
                        ),
                    ],
                  ),
                ),
              ],
            ],
          ),
        ),
      ],
    );
  }
}
