import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';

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
      _lastVerify = null;
      _lastExtract = null;
      final arch = widget.inspection?.archivePath;
      if (arch != null && !Platform.isAndroid) {
        final f = File(arch);
        final sep = Platform.pathSeparator;
        final stem = f.path.split(sep).last.replaceAll(RegExp(r'\.(prism|prsm|zip)$', caseSensitive: false), '');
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
        title: s.t('무결성 검사 중', 'Verifying Archive'),
        task: () => PrismFfi.verifyArchive(
          archivePath: info.archivePath,
          password: widget.currentPassword,
        ),
      );
      if (res != null && mounted) {
        setState(() => _lastVerify = res);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(s.t('무결성 검사 통과! (${res.verifiedFiles}개 파일)', 'Verification PASSED (${res.verifiedFiles} files)')),
            backgroundColor: Colors.green.shade800,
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
    if (selectedOnly && _selected.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(s.t('추출할 항목을 체크하세요.', 'Select entries to extract first.')),
        ),
      );
      return;
    }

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
            ? s.t('선택 항목 압축 해제 중', 'Extracting Selected')
            : s.t('전체 압축 해제 중', 'Extracting All'),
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
                '압축 해제 완료: ${res.extractedFiles}개 파일 (${formatBytes(res.extractedBytes)})',
                'Extracted ${res.extractedFiles} files (${formatBytes(res.extractedBytes)})',
              ),
            ),
            backgroundColor: const Color(0xFF0E7490),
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
    final s = widget.s;
    final info = widget.inspection;
    final theme = Theme.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();

    final filteredEntries = info == null
        ? const <ArchiveEntryInfo>[]
        : info.entries
            .where((e) => query.isEmpty || e.path.toLowerCase().contains(query))
            .toList();

    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        // Open bar
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Wrap(
              spacing: 10,
              runSpacing: 10,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                FilledButton.icon(
                  onPressed: _pickArchiveFile,
                  icon: const Icon(Icons.folder_open_rounded, size: 18),
                  label: Text(s.t('압축 파일 열기 (.prism / .prsm / .zip)', 'Open Archive')),
                ),
                OutlinedButton.icon(
                  onPressed: _pickViaBuiltIn,
                  icon: const Icon(Icons.explore_outlined, size: 18),
                  label: Text(s.t('내장 탐색기', 'Built-in Browser')),
                ),
                if (info != null) ...[
                  FilledButton.tonalIcon(
                    onPressed: _verifyCurrent,
                    icon: const Icon(Icons.verified_user_outlined, size: 18),
                    label: Text(s.t('무결성 검증', 'Verify')),
                  ),
                  if (info.blocks.isNotEmpty)
                    OutlinedButton.icon(
                      onPressed: widget.onJumpToInspector,
                      icon: const Icon(Icons.analytics_outlined, size: 18),
                      label: Text(s.t('블록 분석 보기', 'Block Inspector')),
                    ),
                ],
              ],
            ),
          ),
        ),

        if (info == null) ...[
          const SizedBox(height: 20),
          Card(
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 48, horizontal: 24),
              child: Column(
                children: [
                  const Icon(Icons.unarchive_outlined, size: 48, color: Color(0xFF38BDF8)),
                  const SizedBox(height: 12),
                  Text(
                    s.t('열려 있는 압축 파일이 없습니다', 'No Archive Opened'),
                    style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 6),
                  Text(
                    s.t(
                      '.prism(다중·암호화), .prsm(PRISM 스트림), .zip 파일을 열어 목록 확인 및 선택 해제를 할 수 있습니다.',
                      'Open any .prism, .prsm, or .zip archive to browse entries, verify checksums, and extract.',
                    ),
                    textAlign: TextAlign.center,
                    style: const TextStyle(color: Colors.white60),
                  ),
                ],
              ),
            ),
          ),
        ] else ...[
          const SizedBox(height: 14),
          // Archive Summary Banner
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    info.archivePath.split(Platform.pathSeparator).last,
                    style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 4),
                  Text(info.archivePath,
                      style: const TextStyle(fontSize: 11, color: Colors.white54)),
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      Chip(label: Text(info.format.toUpperCase())),
                      if (info.solid) Chip(label: Text(s.t('솔리드', 'Solid'))),
                      if (info.encrypted)
                        const Chip(
                          avatar: Icon(Icons.lock, size: 15),
                          label: Text('AES-256-GCM'),
                        ),
                      Chip(
                        label: Text(
                          '${formatBytes(info.originalSize)} → ${formatBytes(info.compressedSize)} (${info.ratio.toStringAsFixed(2)}x)',
                        ),
                      ),
                      Chip(label: Text('${info.bpb.toStringAsFixed(2)} bpb')),
                      Chip(
                        label: Text('${info.fileCount} files / ${info.dirCount} dirs'),
                      ),
                    ],
                  ),
                  if (_lastVerify != null) ...[
                    const SizedBox(height: 10),
                    Container(
                      padding: const EdgeInsets.all(10),
                      decoration: BoxDecoration(
                        borderRadius: BorderRadius.circular(8),
                        color: Colors.green.withValues(alpha: 0.14),
                        border: Border.all(color: Colors.greenAccent.withValues(alpha: 0.4)),
                      ),
                      child: Row(
                        children: [
                          const Icon(Icons.verified, color: Color(0xFF4ADE80), size: 18),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Text(
                              _lastVerify!.message,
                              style: const TextStyle(fontSize: 12),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
          const SizedBox(height: 14),

          // Entries Browser
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _searchCtrl,
                          onChanged: (_) => setState(() {}),
                          decoration: InputDecoration(
                            prefixIcon: const Icon(Icons.search, size: 18),
                            hintText: s.t('내부 파일 검색...', 'Filter entries...'),
                            border: const OutlineInputBorder(),
                            isDense: true,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      TextButton(
                        onPressed: () {
                          setState(() {
                            if (_selected.length == filteredEntries.length) {
                              _selected.clear();
                            } else {
                              _selected
                                ..clear()
                                ..addAll(filteredEntries.map((e) => e.path));
                            }
                          });
                        },
                        child: Text(
                          _selected.length == filteredEntries.length && filteredEntries.isNotEmpty
                              ? s.t('선택 해제', 'Deselect All')
                              : s.t('전체 선택', 'Select All'),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Container(
                    constraints: const BoxConstraints(maxHeight: 300),
                    decoration: BoxDecoration(
                      border: Border.all(color: Colors.white12),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: ListView.separated(
                      shrinkWrap: true,
                      itemCount: filteredEntries.length,
                      separatorBuilder: (_, __) => const Divider(height: 1),
                      itemBuilder: (_, idx) {
                        final e = filteredEntries[idx];
                        final checked = _selected.contains(e.path);
                        return CheckboxListTile(
                          dense: true,
                          value: checked,
                          onChanged: (v) {
                            setState(() {
                              if (v == true) {
                                _selected.add(e.path);
                              } else {
                                _selected.remove(e.path);
                              }
                            });
                          },
                          secondary: Icon(
                            e.isDir ? Icons.folder_rounded : Icons.insert_drive_file_outlined,
                            color: e.isDir ? const Color(0xFF38BDF8) : Colors.white70,
                            size: 20,
                          ),
                          title: Text(e.path, overflow: TextOverflow.ellipsis),
                          subtitle: Text(
                            e.isDir
                                ? s.t('폴더', 'Directory')
                                : '${formatBytes(e.size)} → ${formatBytes(e.compressedSize)}  |  CRC32: ${e.crcHex}',
                            style: const TextStyle(fontSize: 11, color: Colors.white60),
                          ),
                        );
                      },
                    ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 14),

          // Extract Action Card
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    s.t('압축 풀기 대상 폴더', 'Extract Destination'),
                    style: theme.textTheme.titleSmall?.copyWith(fontWeight: FontWeight.bold),
                  ),
                  const SizedBox(height: 8),
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _destDirCtrl,
                          decoration: const InputDecoration(
                            border: OutlineInputBorder(),
                            isDense: true,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      OutlinedButton.icon(
                        onPressed: _pickDestDir,
                        icon: const Icon(Icons.folder_open, size: 18),
                        label: Text(s.t('폴더 선택', 'Choose')),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 10,
                    runSpacing: 10,
                    children: [
                      FilledButton.icon(
                        onPressed: () => _extract(selectedOnly: false),
                        icon: const Icon(Icons.unarchive_rounded),
                        label: Text(s.t('전체 풀기', 'Extract All')),
                      ),
                      if (info.format != 'prsm')
                        FilledButton.tonalIcon(
                          onPressed: _selected.isEmpty
                              ? null
                              : () => _extract(selectedOnly: true),
                          icon: const Icon(Icons.checklist_rounded),
                          label: Text(
                            s.t('선택 항목 풀기 (${_selected.length})', 'Extract Selected (${_selected.length})'),
                          ),
                        ),
                    ],
                  ),
                  if (_lastExtract != null) ...[
                    const SizedBox(height: 12),
                    Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        borderRadius: BorderRadius.circular(8),
                        color: const Color(0xFF0F2940),
                      ),
                      child: Row(
                        children: [
                          const Icon(Icons.check_circle, color: Color(0xFF4ADE80)),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Text(
                              '${_lastExtract!.outputDir}\n${_lastExtract!.extractedFiles} files, ${_lastExtract!.extractedDirs} dirs (${formatBytes(_lastExtract!.extractedBytes)}) · ${_lastExtract!.speedMbps.toStringAsFixed(1)} MB/s',
                              style: const TextStyle(fontSize: 12),
                            ),
                          ),
                          if (_lastExtract!.extractedPaths.isNotEmpty)
                            IconButton(
                              tooltip: s.t('추출 파일 공유', 'Share Extracted'),
                              icon: const Icon(Icons.share_outlined),
                              onPressed: () async {
                                final shareFiles = _lastExtract!.extractedPaths
                                    .take(10)
                                    .map((p) => XFile(p))
                                    .toList();
                                try {
                                  await SharePlus.instance
                                      .share(ShareParams(files: shareFiles));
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
          ),
        ],
      ],
    );
  }
}
