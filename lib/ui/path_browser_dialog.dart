import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';
import 'prism_theme.dart';

/// Resolves a sensible default user-writable working directory across Windows, Linux, and Android.
Future<String> getDefaultWorkingDirectory() async {
  try {
    if (Platform.isAndroid) {
      final ext = await getExternalStorageDirectory();
      if (ext != null && await ext.exists()) return ext.path;
      final docs = await getApplicationDocumentsDirectory();
      return docs.path;
    }
    final dl = await getDownloadsDirectory();
    if (dl != null && await dl.exists()) return dl.path;
    final docs = await getApplicationDocumentsDirectory();
    if (await docs.exists()) return docs.path;
  } catch (_) {}
  final home = Platform.environment['HOME'] ?? Platform.environment['USERPROFILE'];
  if (home != null && Directory(home).existsSync()) return home;
  return Directory.current.path;
}

/// Runs an asynchronous native FFI task while showing a real-time progress modal.
Future<T?> runWithProgressDialog<T>({
  required BuildContext context,
  required AppStrings s,
  required String title,
  required Future<T> Function() task,
}) async {
  final completer = Completer<T?>();
  Object? caughtError;
  bool dialogOpen = true;

  showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => _ProgressModal(
      title: title,
      s: s,
      onCancel: PrismFfi.cancelOperation,
    ),
  ).then((_) {
    dialogOpen = false;
  });

  try {
    final result = await task();
    if (dialogOpen && context.mounted) {
      Navigator.of(context, rootNavigator: true).pop();
    }
    completer.complete(result);
  } catch (e) {
    caughtError = e;
    if (dialogOpen && context.mounted) {
      Navigator.of(context, rootNavigator: true).pop();
    }
    completer.completeError(caughtError);
  }

  return completer.future;
}

class _ProgressModal extends StatefulWidget {
  final String title;
  final AppStrings s;
  final VoidCallback onCancel;

  const _ProgressModal({
    required this.title,
    required this.s,
    required this.onCancel,
  });

  @override
  State<_ProgressModal> createState() => _ProgressModalState();
}

class _ProgressModalState extends State<_ProgressModal> {
  Timer? _timer;
  ProgressSnapshot _snap =
      const ProgressSnapshot(doneBytes: 0, totalBytes: 0, phase: 0);
  bool _cancelling = false;

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(const Duration(milliseconds: 60), (_) {
      if (!mounted) return;
      setState(() => _snap = PrismFfi.readProgress());
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final hasRatio = _snap.totalBytes > 1;
    final pct = (hasRatio ? _snap.fraction * 100.0 : 0.0).toStringAsFixed(1);

    return Dialog(
      backgroundColor: p.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: p.border),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 390),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  SizedBox(
                    width: 18,
                    height: 18,
                    child: CircularProgressIndicator(
                      strokeWidth: 2.2,
                      color: p.accent,
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      widget.title,
                      style: TextStyle(
                        fontSize: 15.5,
                        fontWeight: FontWeight.w700,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Text(
                _cancelling
                    ? widget.s.t('취소 중...', 'Cancelling...')
                    : widget.s.phaseLabel(_snap.phase),
                style: TextStyle(fontSize: 13, color: p.textSecondary),
              ),
              const SizedBox(height: 12),
              ClipRRect(
                borderRadius: BorderRadius.circular(4),
                child: LinearProgressIndicator(
                  value: hasRatio ? _snap.fraction : null,
                  minHeight: 6,
                  color: p.accent,
                  backgroundColor: p.surfaceSubtle,
                ),
              ),
              if (hasRatio) ...[
                const SizedBox(height: 8),
                Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    Text(
                      _snap.phase == 7
                          ? '${_snap.doneBytes} / ${_snap.totalBytes}'
                          : '${formatBytes(_snap.doneBytes)} / ${formatBytes(_snap.totalBytes)}',
                      style: tabularStyle(
                        TextStyle(fontSize: 12, color: p.textMuted),
                      ),
                    ),
                    Text(
                      '$pct%',
                      style: tabularStyle(
                        TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                          color: p.textPrimary,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
              const SizedBox(height: 14),
              Align(
                alignment: Alignment.centerRight,
                child: PrismGhostButton(
                  height: 34,
                  onPressed: _cancelling
                      ? null
                      : () {
                          setState(() => _cancelling = true);
                          widget.onCancel();
                        },
                  label: widget.s.t('취소', 'Cancel'),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Prompts the user for an archive password (used on PASSWORD_REQUIRED / INVALID_PASSWORD).
Future<String?> showPasswordPromptDialog({
  required BuildContext context,
  required AppStrings s,
  String? errorHint,
}) async {
  final controller = TextEditingController();
  bool obscure = true;
  return showDialog<String>(
    context: context,
    builder: (ctx) {
      final p = PrismPalette.of(ctx);
      return StatefulBuilder(
        builder: (ctx, setLocal) {
          return Dialog(
            backgroundColor: p.surface,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(16),
              side: BorderSide(color: p.border),
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 380),
              child: Padding(
                padding: const EdgeInsets.all(20),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(Icons.lock_outline_rounded, size: 19, color: p.accent),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            s.t('암호화된 아카이브', 'Encrypted Archive'),
                            style: TextStyle(
                              fontSize: 15.5,
                              fontWeight: FontWeight.w700,
                              color: p.textPrimary,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    Text(
                      s.t(
                        'AES-256-GCM 잠금을 해제할 비밀번호를 입력하세요.',
                        'Enter password to unlock AES-256-GCM archive.',
                      ),
                      style: TextStyle(fontSize: 12.5, color: p.textSecondary),
                    ),
                    if (errorHint != null) ...[
                      const SizedBox(height: 8),
                      Text(
                        errorHint,
                        style: TextStyle(color: p.danger, fontSize: 12.5),
                      ),
                    ],
                    const SizedBox(height: 12),
                    TextField(
                      controller: controller,
                      obscureText: obscure,
                      autofocus: true,
                      style: TextStyle(fontSize: 13.5, color: p.textPrimary),
                      onSubmitted: (_) => Navigator.of(ctx).pop(controller.text),
                      decoration: InputDecoration(
                        hintText: s.t('비밀번호', 'Password'),
                        suffixIcon: IconButton(
                          icon: Icon(
                            obscure
                                ? Icons.visibility_outlined
                                : Icons.visibility_off_outlined,
                            size: 16,
                            color: p.textSecondary,
                          ),
                          onPressed: () => setLocal(() => obscure = !obscure),
                        ),
                      ),
                    ),
                    const SizedBox(height: 16),
                    Row(
                      mainAxisAlignment: MainAxisAlignment.end,
                      children: [
                        PrismGhostButton(
                          height: 36,
                          onPressed: () => Navigator.of(ctx).pop(null),
                          label: s.t('취소', 'Cancel'),
                        ),
                        const SizedBox(width: 8),
                        PrismPrimaryButton(
                          height: 36,
                          onPressed: () => Navigator.of(ctx).pop(controller.text),
                          label: s.t('잠금 해제', 'Unlock'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          );
        },
      );
    },
  );
}

enum BrowserPickMode { file, directory, any }

/// Built-in cross-platform folder & file browser dialog.
Future<String?> showBuiltInPathBrowser({
  required BuildContext context,
  required AppStrings s,
  required BrowserPickMode mode,
  String? initialDir,
  List<String>? allowedExtensions,
}) async {
  final startDir = initialDir ?? await getDefaultWorkingDirectory();
  if (!context.mounted) return null;
  return showDialog<String>(
    context: context,
    builder: (ctx) => _BuiltInPathBrowserDialog(
      s: s,
      mode: mode,
      initialDir: startDir,
      allowedExtensions: allowedExtensions,
    ),
  );
}

class _BuiltInPathBrowserDialog extends StatefulWidget {
  final AppStrings s;
  final BrowserPickMode mode;
  final String initialDir;
  final List<String>? allowedExtensions;

  const _BuiltInPathBrowserDialog({
    required this.s,
    required this.mode,
    required this.initialDir,
    this.allowedExtensions,
  });

  @override
  State<_BuiltInPathBrowserDialog> createState() =>
      _BuiltInPathBrowserDialogState();
}

class _BuiltInPathBrowserDialogState extends State<_BuiltInPathBrowserDialog> {
  late TextEditingController _pathCtrl;
  String _currentDir = '';
  List<FileSystemEntity> _entities = [];
  String? _error;

  @override
  void initState() {
    super.initState();
    _currentDir = widget.initialDir;
    _pathCtrl = TextEditingController(text: _currentDir);
    _loadDir(_currentDir);
  }

  @override
  void dispose() {
    _pathCtrl.dispose();
    super.dispose();
  }

  void _loadDir(String path) {
    try {
      final dir = Directory(path);
      if (!dir.existsSync()) {
        setState(() =>
            _error = widget.s.t('폴더가 존재하지 않습니다.', 'Directory does not exist.'));
        return;
      }
      final items = dir.listSync(followLinks: false);
      items.sort((a, b) {
        final aDir = a is Directory;
        final bDir = b is Directory;
        if (aDir != bDir) return aDir ? -1 : 1;
        return a.path.toLowerCase().compareTo(b.path.toLowerCase());
      });
      setState(() {
        _currentDir = dir.path;
        _pathCtrl.text = _currentDir;
        _entities = items;
        _error = null;
      });
    } catch (e) {
      setState(() => _error = e.toString());
    }
  }

  bool _matchesFilter(String path) {
    final exts = widget.allowedExtensions;
    if (exts == null || exts.isEmpty) return true;
    final lower = path.toLowerCase();
    return exts.any((e) => lower.endsWith('.${e.toLowerCase()}'));
  }

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final sep = Platform.pathSeparator;

    return Dialog(
      backgroundColor: p.surface,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: p.border),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560, maxHeight: 500),
        child: Padding(
          padding: const EdgeInsets.all(18),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      widget.mode == BrowserPickMode.directory
                          ? widget.s.t('폴더 선택', 'Select Folder')
                          : widget.s.t('파일 · 폴더 탐색', 'Browse Files'),
                      style: TextStyle(
                        fontSize: 15.5,
                        fontWeight: FontWeight.w700,
                        color: p.textPrimary,
                      ),
                    ),
                  ),
                  IconButton(
                    icon: Icon(Icons.close, size: 18, color: p.textSecondary),
                    visualDensity: VisualDensity.compact,
                    onPressed: () => Navigator.of(context).pop(null),
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Row(
                children: [
                  IconButton(
                    tooltip: widget.s.t('상위 폴더', 'Up'),
                    icon: Icon(Icons.arrow_upward_rounded,
                        size: 18, color: p.textSecondary),
                    onPressed: () {
                      final parent = Directory(_currentDir).parent.path;
                      if (parent != _currentDir) _loadDir(parent);
                    },
                  ),
                  Expanded(
                    child: TextField(
                      controller: _pathCtrl,
                      style: TextStyle(fontSize: 13, color: p.textPrimary),
                      decoration: InputDecoration(
                        hintText: widget.s.t('경로 입력', 'Enter path'),
                      ),
                      onSubmitted: (val) {
                        final trimmed = val.trim();
                        if (File(trimmed).existsSync() &&
                            widget.mode != BrowserPickMode.directory) {
                          Navigator.of(context).pop(trimmed);
                        } else {
                          _loadDir(trimmed);
                        }
                      },
                    ),
                  ),
                  const SizedBox(width: 6),
                  IconButton(
                    tooltip: widget.s.t('이동', 'Go'),
                    icon: Icon(Icons.subdirectory_arrow_right_rounded,
                        size: 18, color: p.textSecondary),
                    onPressed: () => _loadDir(_pathCtrl.text.trim()),
                  ),
                ],
              ),
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(_error!,
                      style: TextStyle(fontSize: 12, color: p.danger)),
                ),
              const SizedBox(height: 10),
              Expanded(
                child: Container(
                  decoration: BoxDecoration(
                    color: p.surfaceSubtle,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: p.border),
                  ),
                  child: ListView.separated(
                    itemCount: _entities.length,
                    separatorBuilder: (_, __) => Divider(height: 1, color: p.border),
                    itemBuilder: (_, idx) {
                      final ent = _entities[idx];
                      final isDir = ent is Directory;
                      final name = ent.path.split(sep).last;
                      final allowed = isDir || _matchesFilter(ent.path);
                      return InkWell(
                        onTap: allowed || isDir
                            ? () {
                                if (isDir) {
                                  _loadDir(ent.path);
                                } else if (widget.mode !=
                                        BrowserPickMode.directory &&
                                    allowed) {
                                  Navigator.of(context).pop(ent.path);
                                }
                              }
                            : null,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                              horizontal: 12, vertical: 8),
                          child: Row(
                            children: [
                              Icon(
                                isDir
                                    ? Icons.folder_rounded
                                    : Icons.insert_drive_file_outlined,
                                size: 17,
                                color: isDir
                                    ? p.accent
                                    : (allowed ? p.textSecondary : p.textMuted),
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Text(
                                  name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13,
                                    color: (isDir || allowed)
                                        ? p.textPrimary
                                        : p.textMuted,
                                  ),
                                ),
                              ),
                              if (isDir && widget.mode != BrowserPickMode.file)
                                PrismGhostButton(
                                  height: 28,
                                  onPressed: () =>
                                      Navigator.of(context).pop(ent.path),
                                  label: widget.s.t('선택', 'Pick'),
                                ),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ),
              const SizedBox(height: 14),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  PrismGhostButton(
                    height: 36,
                    onPressed: () => Navigator.of(context).pop(null),
                    label: widget.s.t('취소', 'Cancel'),
                  ),
                  if (widget.mode != BrowserPickMode.file) ...[
                    const SizedBox(width: 8),
                    PrismPrimaryButton(
                      height: 36,
                      onPressed: () => Navigator.of(context).pop(_currentDir),
                      icon: Icons.check_rounded,
                      label: widget.s.t('현재 폴더 선택', 'Use Folder'),
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
