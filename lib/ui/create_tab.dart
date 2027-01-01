import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'path_browser_dialog.dart';
import 'prism_theme.dart';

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
          dialogTitle: widget.s.t('저장 폴더 선택', 'Choose Destination Folder'),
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
      _showSnack(s.t('압축할 파일이나 폴더를 추가하세요.', 'Add files or folders first.'),
          isError: true);
      return;
    }
    if (_format == 'prsm' &&
        (_inputs.length > 1 || Directory(_inputs.first).existsSync())) {
      _showSnack(
        s.t(
          '.prsm은 단일 파일 전용입니다. 다중 파일·폴더는 .prism을 선택하세요.',
          '.prsm accepts a single file only. Choose .prism for folders or multiple files.',
        ),
        isError: true,
      );
      return;
    }
    String? pwd;
    if (_format == 'prism' && _encrypt) {
      if (_pwdCtrl.text.isEmpty) {
        _showSnack(s.t('비밀번호를 입력하세요.', 'Enter an encryption password.'),
            isError: true);
        return;
      }
      if (_pwdCtrl.text != _pwdConfirmCtrl.text) {
        _showSnack(s.t('비밀번호가 일치하지 않습니다.', 'Passwords do not match.'),
            isError: true);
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
        title: s.t('압축 중', 'Compressing'),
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
            '압축 완료 · ${result.ratio.toStringAsFixed(2)}× (${result.bpb.toStringAsFixed(2)} bpb)',
            'Compressed · ${result.ratio.toStringAsFixed(2)}× (${result.bpb.toStringAsFixed(2)} bpb)',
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
    final p = PrismPalette.of(context);
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(msg),
        backgroundColor: isError ? p.danger : null,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final s = widget.s;
    final estSize = _estimateInputSize();
    final compact = MediaQuery.of(context).size.width < 560;
    final pad = compact ? 14.0 : 24.0;

    return ListView(
      padding: EdgeInsets.all(pad),
      children: [
        // 1. Minimalist Staging Drop-Zone / File List
        if (_inputs.isEmpty)
          PrismSurface(
            padding: EdgeInsets.symmetric(
              vertical: compact ? 28 : 40,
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
                  child: Icon(Icons.layers_outlined, size: 22, color: p.accent),
                ),
                const SizedBox(height: 14),
                Text(
                  s.t('파일 또는 폴더 추가', 'Add files or folders'),
                  style: TextStyle(
                    fontSize: 16,
                    fontWeight: FontWeight.w700,
                    color: p.textPrimary,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  s.t(
                    '.prism · .prsm · .zip 무손실 압축',
                    'Lossless .prism · .prsm · .zip archiving',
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
                      onPressed: _pickFiles,
                      icon: Icons.add_rounded,
                      label: s.t('파일 선택', 'Add Files'),
                      height: 38,
                    ),
                    PrismGhostButton(
                      onPressed: _pickFolder,
                      icon: Icons.create_new_folder_outlined,
                      label: s.t('폴더 선택', 'Add Folder'),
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
          )
        else
          PrismSurface(
            padding: const EdgeInsets.all(14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  alignment: WrapAlignment.spaceBetween,
                  children: [
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          s.t('선택 항목 ${_inputs.length}개', '${_inputs.length} selected'),
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w700,
                            color: p.textPrimary,
                          ),
                        ),
                        if (estSize > 0) ...[
                          const SizedBox(width: 8),
                          PrismBadge(label: formatBytes(estSize)),
                        ],
                      ],
                    ),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        PrismGhostButton(
                          onPressed: _pickFiles,
                          icon: Icons.add_rounded,
                          label: s.t('파일', 'Files'),
                          height: 32,
                        ),
                        PrismGhostButton(
                          onPressed: _pickFolder,
                          icon: Icons.folder_outlined,
                          label: s.t('폴더', 'Folder'),
                          height: 32,
                        ),
                        PrismGhostButton(
                          onPressed: () => setState(() => _inputs.clear()),
                          icon: Icons.close_rounded,
                          label: s.t('비우기', 'Clear'),
                          height: 32,
                        ),
                      ],
                    ),
                  ],
                ),
                const SizedBox(height: 10),
                Container(
                  constraints: const BoxConstraints(maxHeight: 196),
                  decoration: BoxDecoration(
                    color: p.surfaceSubtle,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: p.border),
                  ),
                  child: ListView.separated(
                    shrinkWrap: true,
                    itemCount: _inputs.length,
                    separatorBuilder: (_, __) => Divider(height: 1, color: p.border),
                    itemBuilder: (_, i) {
                      final path = _inputs[i];
                      final isDir = Directory(path).existsSync();
                      final sep = Platform.pathSeparator;
                      final name = path.split(sep).where((e) => e.isNotEmpty).last;
                      final parent = isDir
                          ? Directory(path).parent.path
                          : File(path).parent.path;
                      return SizedBox(
                        height: 40,
                        child: Padding(
                          padding: const EdgeInsets.only(left: 12, right: 4),
                          child: Row(
                            children: [
                              Icon(
                                isDir
                                    ? Icons.folder_rounded
                                    : Icons.insert_drive_file_outlined,
                                size: 17,
                                color: isDir ? p.accent : p.textSecondary,
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Row(
                                  children: [
                                    Flexible(
                                      child: Text(
                                        name,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: TextStyle(
                                          fontSize: 13,
                                          fontWeight: FontWeight.w500,
                                          color: p.textPrimary,
                                        ),
                                      ),
                                    ),
                                    if (!compact) ...[
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          parent,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 11.5,
                                            color: p.textMuted,
                                          ),
                                        ),
                                      ),
                                    ],
                                  ],
                                ),
                              ),
                              IconButton(
                                icon: Icon(Icons.close, size: 15, color: p.textMuted),
                                visualDensity: VisualDensity.compact,
                                onPressed: () => setState(() => _inputs.removeAt(i)),
                              ),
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

        const SizedBox(height: 14),

        // 2. Unified Options & Output Action Surface
        PrismSurface(
          padding: EdgeInsets.all(compact ? 14 : 18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Format & Level Row
              Wrap(
                spacing: 16,
                runSpacing: 12,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        s.t('포맷', 'Format'),
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w600,
                          color: p.textMuted,
                        ),
                      ),
                      const SizedBox(height: 6),
                      PrismSegmentedPills<String>(
                        compact: compact,
                        value: _format,
                        options: const [
                          PrismSegmentOption(value: 'prism', label: '.prism'),
                          PrismSegmentOption(value: 'prsm', label: '.prsm'),
                          PrismSegmentOption(value: 'zip', label: '.zip'),
                        ],
                        onChanged: (fmt) {
                          setState(() {
                            _format = fmt;
                            if (fmt != 'prism') _encrypt = false;
                            _syncOutputExtension(fmt);
                          });
                        },
                      ),
                    ],
                  ),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        s.t('압축 강도', 'Level'),
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w600,
                          color: p.textMuted,
                        ),
                      ),
                      const SizedBox(height: 6),
                      PrismSegmentedPills<int>(
                        compact: compact,
                        value: _level,
                        options: [
                          PrismSegmentOption(value: 1, label: s.t('빠름', 'Fast')),
                          PrismSegmentOption(value: 3, label: s.t('균형', 'Balanced')),
                          PrismSegmentOption(value: 9, label: s.t('최고', 'Ultra')),
                        ],
                        onChanged: (lvl) => setState(() => _level = lvl),
                      ),
                    ],
                  ),
                ],
              ),

              if (_format == 'prism') ...[
                const SizedBox(height: 14),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    PrismToggleChip(
                      selected: _solid,
                      icon: Icons.layers_rounded,
                      label: s.t('솔리드 압축', 'Solid'),
                      onChanged: (v) => setState(() => _solid = v),
                    ),
                    PrismToggleChip(
                      selected: _encrypt,
                      icon: Icons.lock_outline_rounded,
                      label: s.t('AES-256 암호', 'AES-256 Encrypt'),
                      onChanged: (v) => setState(() => _encrypt = v),
                    ),
                  ],
                ),
                if (_encrypt) ...[
                  const SizedBox(height: 12),
                  if (compact)
                    Column(
                      children: [
                        _buildPasswordField(s, isConfirm: false),
                        const SizedBox(height: 8),
                        _buildPasswordField(s, isConfirm: true),
                      ],
                    )
                  else
                    Row(
                      children: [
                        Expanded(child: _buildPasswordField(s, isConfirm: false)),
                        const SizedBox(width: 10),
                        Expanded(child: _buildPasswordField(s, isConfirm: true)),
                      ],
                    ),
                ],
              ],

              Padding(
                padding: const EdgeInsets.symmetric(vertical: 14),
                child: Divider(height: 1, color: p.border),
              ),

              // Output Path + Primary Compress CTA
              if (compact)
                Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _buildOutputField(p, s),
                    const SizedBox(height: 10),
                    PrismPrimaryButton(
                      onPressed: _startCompression,
                      icon: Icons.compress_rounded,
                      label: s.t('압축하기', 'Compress'),
                      height: 42,
                      expand: true,
                    ),
                  ],
                )
              else
                Row(
                  children: [
                    Expanded(child: _buildOutputField(p, s)),
                    const SizedBox(width: 10),
                    PrismPrimaryButton(
                      onPressed: _startCompression,
                      icon: Icons.compress_rounded,
                      label: s.t('압축하기', 'Compress'),
                      height: 42,
                    ),
                  ],
                ),
            ],
          ),
        ),

        // 3. Sleek Completion Banner
        if (_lastResult != null) ...[
          const SizedBox(height: 14),
          PrismSurface(
            padding: EdgeInsets.zero,
            borderColor: p.success.withValues(alpha: 0.4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const ClipRRect(
                  borderRadius: BorderRadius.vertical(top: Radius.circular(13)),
                  child: PrismSpectrumLine(height: 2.5, radius: 0),
                ),
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Icon(Icons.check_circle_rounded, size: 18, color: p.success),
                          Text(
                            '${_lastResult!.ratio.toStringAsFixed(2)}× ${s.t('압축 완료', 'Compressed')}',
                            style: tabularStyle(
                              TextStyle(
                                fontSize: 15,
                                fontWeight: FontWeight.w700,
                                color: p.textPrimary,
                              ),
                            ),
                          ),
                          PrismBadge(
                            label: '${_lastResult!.bpb.toStringAsFixed(2)} bpb',
                            color: p.accent,
                          ),
                          if (_lastResult!.encrypted)
                            PrismBadge(
                              icon: Icons.lock_rounded,
                              label: 'AES-256',
                              color: p.success,
                            ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      Text(
                        '${formatBytes(_lastResult!.originalSize)} → ${formatBytes(_lastResult!.compressedSize)}  ·  ${_lastResult!.speedMbps.toStringAsFixed(1)} MB/s  ·  ${_lastResult!.fileCount} files',
                        style: tabularStyle(
                          TextStyle(fontSize: 12.5, color: p.textSecondary),
                        ),
                      ),
                      const SizedBox(height: 12),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: [
                          PrismGhostButton(
                            onPressed: () => widget.onOpenCreatedArchive(
                              _lastResult!.outputPath,
                              _encrypt ? _pwdCtrl.text : null,
                            ),
                            icon: Icons.visibility_outlined,
                            label: s.t('열기', 'Open'),
                            height: 34,
                          ),
                          PrismGhostButton(
                            onPressed: () async {
                              try {
                                await SharePlus.instance.share(
                                  ShareParams(files: [XFile(_lastResult!.outputPath)]),
                                );
                              } catch (_) {}
                            },
                            icon: Icons.share_outlined,
                            label: s.t('공유', 'Share'),
                            height: 34,
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
      ],
    );
  }

  Widget _buildPasswordField(AppStrings s, {required bool isConfirm}) {
    final p = PrismPalette.of(context);
    return TextField(
      controller: isConfirm ? _pwdConfirmCtrl : _pwdCtrl,
      obscureText: _obscurePwd,
      style: TextStyle(fontSize: 13, color: p.textPrimary),
      decoration: InputDecoration(
        hintText: isConfirm ? s.t('비밀번호 확인', 'Confirm password') : s.t('비밀번호', 'Password'),
        suffixIcon: isConfirm
            ? null
            : IconButton(
                icon: Icon(
                  _obscurePwd ? Icons.visibility_outlined : Icons.visibility_off_outlined,
                  size: 16,
                  color: p.textSecondary,
                ),
                onPressed: () => setState(() => _obscurePwd = !_obscurePwd),
              ),
      ),
    );
  }

  Widget _buildOutputField(PrismPalette p, AppStrings s) {
    return TextField(
      controller: _outputCtrl,
      style: TextStyle(fontSize: 13, color: p.textPrimary),
      decoration: InputDecoration(
        hintText: s.t('저장 경로', 'Output path'),
        prefixIcon: IconButton(
          tooltip: s.t('저장 폴더 선택', 'Choose folder'),
          icon: Icon(Icons.folder_open_rounded, size: 17, color: p.textSecondary),
          onPressed: _pickOutputPath,
        ),
      ),
    );
  }
}
