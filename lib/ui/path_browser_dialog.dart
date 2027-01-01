import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import '../ffi/prism_ffi.dart';
import '../l10n/strings.dart';
import '../models/archive_models.dart';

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

/// Runs an asynchronous native FFI task while showing a real-time progress dialog
/// polling `PrismFfi.readProgress()` every 60ms with cooperative cancel support.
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
    builder: (dialogCtx) {
      return _ProgressModal(
        title: title,
        s: s,
        onCancel: () {
          PrismFfi.cancelOperation();
        },
      );
    },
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
      setState(() {
        _snap = PrismFfi.readProgress();
      });
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final hasRatio = _snap.totalBytes > 1;
    final pct = (hasRatio ? _snap.fraction * 100.0 : 0.0).toStringAsFixed(1);
    return AlertDialog(
      title: Row(
        children: [
          const SizedBox(
            width: 20,
            height: 20,
            child: CircularProgressIndicator(strokeWidth: 2.5),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(widget.title, style: const TextStyle(fontSize: 17)),
          ),
        ],
      ),
      content: SizedBox(
        width: 380,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              _cancelling
                  ? widget.s.t('취소 요청 중...', 'Cancelling...')
                  : widget.s.phaseLabel(_snap.phase),
              style: Theme.of(context).textTheme.bodyMedium,
            ),
            const SizedBox(height: 12),
            LinearProgressIndicator(
              value: hasRatio ? _snap.fraction : null,
              minHeight: 8,
              borderRadius: BorderRadius.circular(4),
            ),
            const SizedBox(height: 8),
            if (hasRatio)
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text(
                    _snap.phase == 7
                        ? '${_snap.doneBytes} / ${_snap.totalBytes}'
                        : '${formatBytes(_snap.doneBytes)} / ${formatBytes(_snap.totalBytes)}',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                  Text(
                    '$pct%',
                    style: Theme.of(context)
                        .textTheme
                        .bodySmall
                        ?.copyWith(fontWeight: FontWeight.bold),
                  ),
                ],
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _cancelling
              ? null
              : () {
                  setState(() => _cancelling = true);
                  widget.onCancel();
                },
          child: Text(widget.s.t('작업 취소', 'Cancel')),
        ),
      ],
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
      return StatefulBuilder(
        builder: (ctx, setLocal) {
          return AlertDialog(
            title: Row(
              children: [
                const Icon(Icons.lock_outline, color: Color(0xFF38BDF8)),
                const SizedBox(width: 8),
                Text(s.t('암호화된 PRISM 아카이브', 'Encrypted PRISM Archive')),
              ],
            ),
            content: SizedBox(
              width: 360,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    s.t(
                      'AES-256-GCM으로 잠겨 있습니다. 비밀번호를 입력하세요.',
                      'Protected with AES-256-GCM. Enter password to unlock.',
                    ),
                  ),
                  if (errorHint != null) ...[
                    const SizedBox(height: 8),
                    Text(
                      errorHint,
                      style: const TextStyle(color: Colors.redAccent, fontSize: 13),
                    ),
                  ],
                  const SizedBox(height: 12),
                  TextField(
                    controller: controller,
                    obscureText: obscure,
                    autofocus: true,
                    onSubmitted: (_) => Navigator.of(ctx).pop(controller.text),
                    decoration: InputDecoration(
                      labelText: s.t('비밀번호', 'Password'),
                      border: const OutlineInputBorder(),
                      suffixIcon: IconButton(
                        icon: Icon(
                          obscure ? Icons.visibility : Icons.visibility_off,
                        ),
                        onPressed: () => setLocal(() => obscure = !obscure),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(null),
                child: Text(s.t('취소', 'Cancel')),
              ),
              FilledButton(
                onPressed: () => Navigator.of(ctx).pop(controller.text),
                child: Text(s.t('잠금 해제', 'Unlock')),
              ),
            ],
          );
        },
      );
    },
  );
}

enum BrowserPickMode { file, directory, any }

/// Built-in cross-platform folder & file browser dialog so users on any Linux desktop
/// or Android environment can reliably browse paths even without portal support.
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
        setState(() => _error = widget.s.t('폴더가 존재하지 않습니다.', 'Directory does not exist.'));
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
    final sep = Platform.pathSeparator;
    return AlertDialog(
      title: Text(
        widget.mode == BrowserPickMode.directory
            ? widget.s.t('폴더 선택 (내장 탐색기)', 'Select Folder (Built-in Browser)')
            : widget.s.t('파일/폴더 선택 (내장 탐색기)', 'Select File / Folder (Built-in Browser)'),
      ),
      content: SizedBox(
        width: 560,
        height: 420,
        child: Column(
          children: [
            Row(
              children: [
                IconButton(
                  tooltip: widget.s.t('상위 폴더', 'Parent Folder'),
                  icon: const Icon(Icons.arrow_upward),
                  onPressed: () {
                    final parent = Directory(_currentDir).parent.path;
                    if (parent != _currentDir) _loadDir(parent);
                  },
                ),
                Expanded(
                  child: TextField(
                    controller: _pathCtrl,
                    decoration: InputDecoration(
                      isDense: true,
                      border: const OutlineInputBorder(),
                      hintText: widget.s.t('경로 직접 입력', 'Enter path directly'),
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
                  icon: const Icon(Icons.subdirectory_arrow_right),
                  onPressed: () => _loadDir(_pathCtrl.text.trim()),
                ),
              ],
            ),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(_error!, style: const TextStyle(color: Colors.redAccent)),
              ),
            const SizedBox(height: 8),
            Expanded(
              child: Container(
                decoration: BoxDecoration(
                  border: Border.all(color: Colors.white12),
                  borderRadius: BorderRadius.circular(8),
                ),
                child: ListView.separated(
                  itemCount: _entities.length,
                  separatorBuilder: (_, __) => const Divider(height: 1),
                  itemBuilder: (_, idx) {
                    final ent = _entities[idx];
                    final isDir = ent is Directory;
                    final name = ent.path.split(sep).last;
                    final allowed = isDir || _matchesFilter(ent.path);
                    return ListTile(
                      dense: true,
                      enabled: allowed || isDir,
                      leading: Icon(
                        isDir ? Icons.folder_rounded : Icons.insert_drive_file_outlined,
                        color: isDir ? const Color(0xFF38BDF8) : Colors.white70,
                        size: 20,
                      ),
                      title: Text(name, overflow: TextOverflow.ellipsis),
                      trailing: isDir && widget.mode != BrowserPickMode.file
                          ? TextButton(
                              onPressed: () => Navigator.of(context).pop(ent.path),
                              child: Text(widget.s.t('선택', 'Pick')),
                            )
                          : null,
                      onTap: () {
                        if (isDir) {
                          _loadDir(ent.path);
                        } else if (widget.mode != BrowserPickMode.directory && allowed) {
                          Navigator.of(context).pop(ent.path);
                        }
                      },
                    );
                  },
                ),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(null),
          child: Text(widget.s.t('취소', 'Cancel')),
        ),
        if (widget.mode != BrowserPickMode.file)
          FilledButton.icon(
            onPressed: () => Navigator.of(context).pop(_currentDir),
            icon: const Icon(Icons.check, size: 18),
            label: Text(widget.s.t('현재 폴더 선택', 'Use Current Folder')),
          ),
      ],
    );
  }
}
