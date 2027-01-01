import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';

class CreateArchiveTab extends StatefulWidget {
  final AppStrings s;
  final void Function(String archivePath, String? password) onOpenCreatedArchive;
  final List<String> initialInputs;
  final CreateResult? initialResult;
  final bool initialEncrypt;

  const CreateArchiveTab({
    super.key,
    required this.s,
    required this.onOpenCreatedArchive,
    this.initialInputs = const [],
    this.initialResult,
    this.initialEncrypt = false,
  });

  @override
  State<CreateArchiveTab> createState() => _CreateArchiveTabState();
}

class _CreateArchiveTabState extends State<CreateArchiveTab> {
  final List<String> _inputs = [];
  String _format = 'prism'; // prism | prsm | zip
  int _level = 3; // 1 | 3 | 9
  bool _solid = true;
  bool _encrypt = false;
  bool _obscurePwd = true;
  final TextEditingController _pwdCtrl = TextEditingController();
  final TextEditingController _pwdConfirmCtrl = TextEditingController();
  final TextEditingController _outputCtrl = TextEditingController();
  CreateResult? _lastResult;

  @override
  void initState() {
    super.initState();
    _inputs.addAll(widget.initialInputs);
    _lastResult = widget.initialResult;
    _encrypt = widget.initialEncrypt;
    if (widget.initialResult != null) {
      _outputCtrl.text = widget.initialResult!.outputPath;
    } else {
      _initDefaultOutput();
    }
  }

  Future<void> _initDefaultOutput() async {
    final dir = await getDefaultWorkingDirectory();
    if (!mounted || _outputCtrl.text.isNotEmpty) return;
    final sep = Platform.pathSeparator;
    setState(() {
      _outputCtrl.text = '$dir${sep}archive.$_format';
    });
  }

  @override
  void dispose() {
    _pwdCtrl.dispose();
    _pwdConfirmCtrl.dispose();
    _outputCtrl.dispose();
    super.dispose();
  }

  void _syncOutputExtension(String newFormat) {
    final cur = _outputCtrl.text.trim();
    if (cur.isEmpty) return;
    String base = cur;
    for (final ext in ['.prism', '.prsm', '.zip']) {
      if (base.toLowerCase().endsWith(ext)) {
        base = base.substring(0, base.length - ext.length);
        break;
      }
    }
    _outputCtrl.text = '$base.$newFormat';
  }

  void _addPaths(Iterable<String> paths) {
    final sep = Platform.pathSeparator;
    setState(() {
      for (final p in paths) {
        if (p.isNotEmpty && !_inputs.contains(p)) {
          _inputs.add(p);
        }
      }
      if (_inputs.isNotEmpty) {
        final first = _inputs.first;
        final name = first.split(sep).where((e) => e.isNotEmpty).last;
        final parent = FileSystemEntity.isDirectorySync(first)
            ? Directory(first).parent.path
            : File(first).parent.path;
        if (Platform.isAndroid) {
          final curDir = File(_outputCtrl.text).parent.path;
          _outputCtrl.text = '$curDir$sep$name.$_format';
        } else {
          _outputCtrl.text = '$parent$sep$name.$_format';
        }
      }
    });
  }

  Future<void> _pickFiles() async {
    try {
      final files = await FilePicker.pickFiles();
      final paths = files.map((f) => f.path).whereType<String>().toList();
      if (paths.isNotEmpty) {
        _addPaths(paths);
      }
    } catch (_) {
      if (!mounted) return;
      final picked = await showBuiltInPathBrowser(
        context: context,
        s: widget.s,
        mode: BrowserPickMode.any,
      );
      if (picked != null) _addPaths([picked]);
    }
  }

  Future<void> _pickFolder() async {
    try {
      // ignore: deprecated_member_use
      final dir = await FilePicker.getDirectoryPath();
      if (dir != null) {
        _addPaths([dir]);
        return;
      }
    } catch (_) {}
    if (!mounted) return;
    final picked = await showBuiltInPathBrowser(
      context: context,
      s: widget.s,
      mode: BrowserPickMode.directory,
    );
    if (picked != null) _addPaths([picked]);
  }

  Future<void> _pickViaBuiltIn() async {
    final picked = await showBuiltInPathBrowser(
      context: context,
      s: widget.s,
      mode: BrowserPickMode.any,
    );
    if (picked != null) _addPaths([picked]);
  }

  Future<void> _pickOutputPath() async {
    String? dir;
    try {
      if (!Platform.isAndroid) {
        // ignore: deprecated_member_use
        dir = await FilePicker.getDirectoryPath(
          dialogTitle: widget.s.t('압축 파일 저장 폴더 선택', 'Choose Destination Folder'),
        );
      }
    } catch (_) {}

    if (dir == null && mounted) {
      dir = await showBuiltInPathBrowser(
        context: context,
        s: widget.s,
        mode: BrowserPickMode.directory,
      );
    }
    if (dir != null && mounted) {
      final sep = Platform.pathSeparator;
      final curName = _outputCtrl.text.split(sep).last;
      final fname = curName.isEmpty ? 'archive.$_format' : curName;
      setState(() => _outputCtrl.text = '$dir$sep$fname');
    }
  }

  int _estimateInputSize() {
    int sum = 0;
    for (final p in _inputs) {
      try {
        final f = File(p);
        if (f.existsSync()) sum += f.lengthSync();
      } catch (_) {}
    }
    return sum;
  }

  Future<void> _startCompression() async {
    final s = widget.s;
    if (_inputs.isEmpty) {
      _showSnack(s.t('압축할 파일이나 폴더를 먼저 추가하세요.', 'Add files or folders first.'), isError: true);
      return;
    }
    if (_format == 'prsm' && (_inputs.length > 1 || Directory(_inputs.first).existsSync())) {
      _showSnack(
        s.t(
          '단일 스트림(.prsm)은 파일 1개만 압축할 수 있습니다. 폴더/다중 파일은 .prism을 선택하세요.',
          'Single-stream .prsm accepts 1 file only. Use .prism for folders or multiple files.',
        ),
        isError: true,
      );
      return;
    }
    String? pwd;
    if (_format == 'prism' && _encrypt) {
      if (_pwdCtrl.text.isEmpty) {
        _showSnack(s.t('암호화 비밀번호를 입력하세요.', 'Enter an encryption password.'), isError: true);
        return;
      }
      if (_pwdCtrl.text != _pwdConfirmCtrl.text) {
        _showSnack(s.t('비밀번호 확인이 일치하지 않습니다.', 'Password confirmation does not match.'), isError: true);
        return;
      }
      pwd = _pwdCtrl.text;
    }

    String outPath = _outputCtrl.text.trim();
    if (outPath.isEmpty) {
      final dir = await getDefaultWorkingDirectory();
      outPath = '$dir${Platform.pathSeparator}archive.$_format';
      _outputCtrl.text = outPath;
    }
    if (!outPath.toLowerCase().endsWith('.$_format')) {
      outPath = '$outPath.$_format';
      _outputCtrl.text = outPath;
    }

    if (!mounted) return;
    try {
      final result = await runWithProgressDialog<CreateResult>(
        context: context,
        s: s,
        title: s.t('PRISM 압축 진행 중', 'Creating Archive'),
        task: () => PrismFfi.createArchive(
          inputPaths: List<String>.from(_inputs),
          outputPath: outPath,
          format: _format,
          level: _level,
          solid: _format == 'prism' ? _solid : false,
          password: pwd,
        ),
      );
      if (result != null && mounted) {
        setState(() => _lastResult = result);
        _showSnack(
          s.t(
            '압축 완료! ${result.ratio.toStringAsFixed(2)}배 압축 (${result.bpb.toStringAsFixed(2)} bpb)',
            'Archive created! ${result.ratio.toStringAsFixed(2)}x ratio (${result.bpb.toStringAsFixed(2)} bpb)',
          ),
        );
      }
    } on PrismFfiException catch (e) {
      if (mounted) {
        _showSnack(s.errorMessage(e.errorCode, e.message), isError: true);
      }
    } catch (e) {
      if (mounted) _showSnack(e.toString(), isError: true);
    }
  }

  void _showSnack(String msg, {bool isError = false}) {
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(msg),
        backgroundColor: isError ? Colors.red.shade800 : const Color(0xFF0E7490),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.s;
    final theme = Theme.of(context);
    final estSize = _estimateInputSize();

    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        // 1. Input Staging Card
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Icon(Icons.folder_zip_outlined, color: Color(0xFF38BDF8)),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        s.t('1. 압축할 파일 및 폴더 선택', '1. Select Files & Folders'),
                        style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                      ),
                    ),
                    if (_inputs.isNotEmpty)
                      TextButton.icon(
                        onPressed: () => setState(() => _inputs.clear()),
                        icon: const Icon(Icons.delete_sweep_outlined, size: 18),
                        label: Text(s.t('전체 비우기', 'Clear')),
                      ),
                  ],
                ),
                const SizedBox(height: 12),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    FilledButton.icon(
                      onPressed: _pickFiles,
                      icon: const Icon(Icons.add_circle_outline, size: 18),
                      label: Text(s.t('파일 추가', 'Add Files')),
                    ),
                    FilledButton.tonalIcon(
                      onPressed: _pickFolder,
                      icon: const Icon(Icons.create_new_folder_outlined, size: 18),
                      label: Text(s.t('폴더 추가', 'Add Folder')),
                    ),
                    OutlinedButton.icon(
                      onPressed: _pickViaBuiltIn,
                      icon: const Icon(Icons.explore_outlined, size: 18),
                      label: Text(s.t('내장 탐색기', 'Built-in Browser')),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                if (_inputs.isEmpty)
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.symmetric(vertical: 28, horizontal: 16),
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(10),
                      border: Border.all(color: Colors.white12),
                      color: Colors.white.withValues(alpha: 0.02),
                    ),
                    child: Column(
                      children: [
                        const Icon(Icons.upload_file_rounded, size: 36, color: Colors.white38),
                        const SizedBox(height: 8),
                        Text(
                          s.t(
                            '파일 또는 폴더를 추가해 PRISM 무손실 압축을 시작하세요.',
                            'Add files or folders to begin lossless PRISM compression.',
                          ),
                          textAlign: TextAlign.center,
                          style: const TextStyle(color: Colors.white60),
                        ),
                      ],
                    ),
                  )
                else ...[
                  Container(
                    constraints: const BoxConstraints(maxHeight: 200),
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: Colors.white12),
                    ),
                    child: ListView.separated(
                      shrinkWrap: true,
                      itemCount: _inputs.length,
                      separatorBuilder: (_, __) => const Divider(height: 1),
                      itemBuilder: (_, i) {
                        final p = _inputs[i];
                        final isDir = Directory(p).existsSync();
                        return ListTile(
                          dense: true,
                          leading: Icon(
                            isDir ? Icons.folder_rounded : Icons.description_outlined,
                            color: isDir ? const Color(0xFF38BDF8) : Colors.white70,
                            size: 20,
                          ),
                          title: Text(p.split(Platform.pathSeparator).last,
                              overflow: TextOverflow.ellipsis),
                          subtitle: Text(p,
                              style: const TextStyle(fontSize: 11, color: Colors.white54),
                              overflow: TextOverflow.ellipsis),
                          trailing: IconButton(
                            icon: const Icon(Icons.close, size: 18),
                            onPressed: () => setState(() => _inputs.removeAt(i)),
                          ),
                        );
                      },
                    ),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    s.t(
                      '선택 항목: ${_inputs.length}개${estSize > 0 ? ' (직접 선택 파일 약 ${formatBytes(estSize)})' : ''}',
                      'Selected: ${_inputs.length} item(s)${estSize > 0 ? ' (~${formatBytes(estSize)} direct files)' : ''}',
                    ),
                    style: theme.textTheme.bodySmall?.copyWith(color: Colors.white60),
                  ),
                ],
              ],
            ),
          ),
        ),
        const SizedBox(height: 14),

        // 2. Format & Compression Settings Card
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Icon(Icons.tune_rounded, color: Color(0xFFA78BFA)),
                    const SizedBox(width: 8),
                    Text(
                      s.t('2. 포맷 · 압축 강도 · 암호화 설정', '2. Format, Level & Encryption'),
                      style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                    ),
                  ],
                ),
                const SizedBox(height: 14),
                Text(s.t('출력 포맷', 'Archive Format'),
                    style: theme.textTheme.labelLarge),
                const SizedBox(height: 8),
                SegmentedButton<String>(
                  segments: [
                    ButtonSegment(
                      value: 'prism',
                      label: Text(s.t('.prism (다중·폴더)', '.prism (Multi)')),
                      icon: const Icon(Icons.layers_outlined, size: 16),
                    ),
                    ButtonSegment(
                      value: 'prsm',
                      label: Text(s.t('.prsm (단일 SDK)', '.prsm (Stream)')),
                      icon: const Icon(Icons.stream, size: 16),
                    ),
                    ButtonSegment(
                      value: 'zip',
                      label: Text(s.t('.zip (표준 호환)', '.zip (Standard)')),
                      icon: const Icon(Icons.archive_outlined, size: 16),
                    ),
                  ],
                  selected: {_format},
                  onSelectionChanged: (sel) {
                    final fmt = sel.first;
                    setState(() {
                      _format = fmt;
                      if (fmt != 'prism') _encrypt = false;
                      _syncOutputExtension(fmt);
                    });
                  },
                ),
                const SizedBox(height: 16),
                Text(s.t('압축 레벨 (PRISM 엔진 프리셋)', 'Compression Level'),
                    style: theme.textTheme.labelLarge),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 10,
                  runSpacing: 10,
                  children: [
                    _LevelChip(
                      selected: _level == 1,
                      title: s.t('빠름 (-1)', 'Fast (-1)'),
                      subtitle: _format == 'zip' ? 'Deflate -1' : 'LZ-rANS',
                      onTap: () => setState(() => _level = 1),
                    ),
                    _LevelChip(
                      selected: _level == 3,
                      title: s.t('균형 (-3 · 권장)', 'Balanced (-3)'),
                      subtitle: _format == 'zip' ? 'Deflate -6' : 'CM-ARC Lite',
                      onTap: () => setState(() => _level = 3),
                    ),
                    _LevelChip(
                      selected: _level == 9,
                      title: s.t('초고압축 (-9)', 'Ultra (-9)'),
                      subtitle: _format == 'zip' ? 'Deflate -9' : 'CM-ARC Ultra',
                      onTap: () => setState(() => _level = 9),
                    ),
                  ],
                ),
                if (_format == 'prism') ...[
                  const SizedBox(height: 14),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(s.t('솔리드 압축 (Solid Archive)', 'Solid Compression')),
                    subtitle: Text(
                      s.t(
                        '유사한 확장자 파일을 묶어 압축률을 극대화합니다 (선택 해제 시 파일별 독립 압축).',
                        'Clusters similar file types for maximum compression ratio (off = fast independent random access).',
                      ),
                    ),
                    value: _solid,
                    onChanged: (v) => setState(() => _solid = v),
                  ),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(s.t('AES-256-GCM 암호 잠금', 'AES-256-GCM Password Encryption')),
                    subtitle: Text(
                      s.t(
                        'PBKDF2-HMAC-SHA256 (200,000회) 키 파생 + 파일 목록까지 완전 암호화합니다.',
                        'PBKDF2-HMAC-SHA256 (200,000 iters) encrypting both directory index and data.',
                      ),
                    ),
                    value: _encrypt,
                    onChanged: (v) => setState(() => _encrypt = v),
                  ),
                  if (_encrypt) ...[
                    const SizedBox(height: 8),
                    Row(
                      children: [
                        Expanded(
                          child: TextField(
                            controller: _pwdCtrl,
                            obscureText: _obscurePwd,
                            decoration: InputDecoration(
                              labelText: s.t('비밀번호', 'Password'),
                              border: const OutlineInputBorder(),
                              isDense: true,
                              suffixIcon: IconButton(
                                icon: Icon(_obscurePwd
                                    ? Icons.visibility
                                    : Icons.visibility_off),
                                onPressed: () =>
                                    setState(() => _obscurePwd = !_obscurePwd),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: TextField(
                            controller: _pwdConfirmCtrl,
                            obscureText: _obscurePwd,
                            decoration: InputDecoration(
                              labelText: s.t('비밀번호 확인', 'Confirm Password'),
                              border: const OutlineInputBorder(),
                              isDense: true,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                ],
              ],
            ),
          ),
        ),
        const SizedBox(height: 14),

        // 3. Output Path & Action Card
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  s.t('3. 저장 경로 및 압축 시작', '3. Destination & Compress'),
                  style: theme.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.bold),
                ),
                const SizedBox(height: 10),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _outputCtrl,
                        decoration: InputDecoration(
                          labelText: s.t('출력 파일 경로', 'Output Archive Path'),
                          border: const OutlineInputBorder(),
                          isDense: true,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton.icon(
                      onPressed: _pickOutputPath,
                      icon: const Icon(Icons.folder_open, size: 18),
                      label: Text(s.t('변경', 'Browse')),
                    ),
                  ],
                ),
                const SizedBox(height: 14),
                SizedBox(
                  width: double.infinity,
                  height: 48,
                  child: FilledButton.icon(
                    onPressed: _startCompression,
                    icon: const Icon(Icons.compress_rounded),
                    label: Text(
                      s.t('PRISM 압축 시작', 'Start Compression'),
                      style: const TextStyle(fontSize: 15, fontWeight: FontWeight.bold),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),

        // 4. Last Result Summary Card
        if (_lastResult != null) ...[
          const SizedBox(height: 14),
          Card(
            color: const Color(0xFF0F2940),
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      const Icon(Icons.check_circle_rounded, color: Color(0xFF4ADE80)),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          s.t('압축 완료 리포트', 'Compression Complete'),
                          style: theme.textTheme.titleMedium?.copyWith(
                            fontWeight: FontWeight.bold,
                            color: const Color(0xFF4ADE80),
                          ),
                        ),
                      ),
                      if (_lastResult!.encrypted)
                        const Chip(
                          label: Text('AES-256-GCM', style: TextStyle(fontSize: 11)),
                          avatar: Icon(Icons.lock, size: 14),
                        ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Text(_lastResult!.outputPath,
                      style: const TextStyle(fontSize: 12, color: Colors.white70)),
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 12,
                    runSpacing: 8,
                    children: [
                      _MetricPill(
                        label: s.t('원본 → 압축', 'Original → Compressed'),
                        value:
                            '${formatBytes(_lastResult!.originalSize)} → ${formatBytes(_lastResult!.compressedSize)}',
                      ),
                      _MetricPill(
                        label: s.t('압축률', 'Ratio'),
                        value:
                            '${_lastResult!.ratio.toStringAsFixed(2)}x (${_lastResult!.bpb.toStringAsFixed(2)} bpb)',
                      ),
                      _MetricPill(
                        label: s.t('속도', 'Speed'),
                        value:
                            '${_lastResult!.speedMbps.toStringAsFixed(2)} MB/s (${_lastResult!.elapsedSecs.toStringAsFixed(2)}s)',
                      ),
                      _MetricPill(
                        label: s.t('항목', 'Entries'),
                        value: '${_lastResult!.fileCount} files / ${_lastResult!.dirCount} dirs',
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      FilledButton.tonalIcon(
                        onPressed: () => widget.onOpenCreatedArchive(
                          _lastResult!.outputPath,
                          _encrypt ? _pwdCtrl.text : null,
                        ),
                        icon: const Icon(Icons.visibility_outlined, size: 18),
                        label: Text(s.t('아카이브 열어보기 · 인스펙트', 'Open & Inspect')),
                      ),
                      OutlinedButton.icon(
                        onPressed: () async {
                          try {
                            await SharePlus.instance.share(
                              ShareParams(files: [XFile(_lastResult!.outputPath)]),
                            );
                          } catch (_) {}
                        },
                        icon: const Icon(Icons.share_outlined, size: 18),
                        label: Text(s.t('공유 / 내보내기', 'Share')),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ],
      ],
    );
  }
}

class _LevelChip extends StatelessWidget {
  final bool selected;
  final String title;
  final String subtitle;
  final VoidCallback onTap;

  const _LevelChip({
    required this.selected,
    required this.title,
    required this.subtitle,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(10),
      child: Container(
        width: 155,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(10),
          border: Border.all(
            color: selected ? const Color(0xFF38BDF8) : Colors.white12,
            width: selected ? 1.8 : 1,
          ),
          color: selected
              ? const Color(0xFF38BDF8).withValues(alpha: 0.14)
              : Colors.white.withValues(alpha: 0.02),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title,
                style: TextStyle(
                  fontWeight: FontWeight.bold,
                  color: selected ? const Color(0xFF7DD3FC) : Colors.white,
                )),
            const SizedBox(height: 2),
            Text(subtitle,
                style: const TextStyle(fontSize: 11, color: Colors.white60)),
          ],
        ),
      ),
    );
  }
}

class _MetricPill extends StatelessWidget {
  final String label;
  final String value;

  const _MetricPill({required this.label, required this.value});

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(8),
        color: Colors.black26,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: const TextStyle(fontSize: 10, color: Colors.white60)),
          Text(value,
              style: const TextStyle(fontSize: 13, fontWeight: FontWeight.bold)),
        ],
      ),
    );
  }
}
