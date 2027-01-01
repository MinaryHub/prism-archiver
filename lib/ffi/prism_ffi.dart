import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

import '../models/archive_models.dart';

typedef _AbiVersionNative = Uint32 Function();
typedef _AbiVersionDart = int Function();

typedef _EngineVersionNative = Pointer<Utf8> Function();
typedef _EngineVersionDart = Pointer<Utf8> Function();

typedef _InvokeNative = Pointer<Utf8> Function(Pointer<Utf8> reqJson);
typedef _InvokeDart = Pointer<Utf8> Function(Pointer<Utf8> reqJson);

typedef _FreeStringNative = Void Function(Pointer<Utf8> ptr);
typedef _FreeStringDart = void Function(Pointer<Utf8> ptr);

typedef _GetProgressNative = Void Function(
  Pointer<Uint64> doneOut,
  Pointer<Uint64> totalOut,
  Pointer<Uint32> phaseOut,
);
typedef _GetProgressDart = void Function(
  Pointer<Uint64> doneOut,
  Pointer<Uint64> totalOut,
  Pointer<Uint32> phaseOut,
);

typedef _CancelNative = Void Function();
typedef _CancelDart = void Function();

List<String> _libraryCandidatePaths() {
  final exeDir = File(Platform.resolvedExecutable).parent.path;
  final sep = Platform.pathSeparator;
  final cwd = Directory.current.path;

  if (Platform.isWindows) {
    return [
      '$exeDir${sep}prism_archiver_ffi.dll',
      '$cwd${sep}native${sep}target${sep}release${sep}prism_archiver_ffi.dll',
      'native${sep}target${sep}release${sep}prism_archiver_ffi.dll',
      'prism_archiver_ffi.dll',
    ];
  } else if (Platform.isAndroid) {
    return ['libprism_archiver_ffi.so'];
  } else if (Platform.isMacOS) {
    return [
      '$exeDir$sep..${sep}Frameworks${sep}libprism_archiver_ffi.dylib',
      '$exeDir${sep}libprism_archiver_ffi.dylib',
      '$cwd/native/target/release/libprism_archiver_ffi.dylib',
      'libprism_archiver_ffi.dylib',
    ];
  } else {
    return [
      '$exeDir${sep}lib${sep}libprism_archiver_ffi.so',
      '$exeDir${sep}libprism_archiver_ffi.so',
      '$cwd/native/target/release/libprism_archiver_ffi.so',
      'native/target/release/libprism_archiver_ffi.so',
      '/home/antigravity/prism-archiver/native/target/release/libprism_archiver_ffi.so',
      'libprism_archiver_ffi.so',
    ];
  }
}

DynamicLibrary _openLibrary() {
  final errors = <String>[];
  for (final path in _libraryCandidatePaths()) {
    try {
      return DynamicLibrary.open(path);
    } catch (e) {
      errors.add('$path -> $e');
    }
  }
  throw PrismFfiException(
    'NATIVE_LIB_NOT_FOUND',
    'Failed to load PRISM native library. Tried:\n${errors.join('\n')}',
  );
}

/// Top-level isolate worker function that invokes the native C FFI JSON bridge.
String _invokeNativeSync(String requestJson) {
  final lib = _openLibrary();
  final invoke = lib.lookupFunction<_InvokeNative, _InvokeDart>(
    'prism_archiver_invoke',
  );
  final freeString = lib.lookupFunction<_FreeStringNative, _FreeStringDart>(
    'prism_archiver_free_string',
  );

  final reqPtr = requestJson.toNativeUtf8();
  try {
    final respPtr = invoke(reqPtr);
    if (respPtr == nullptr) {
      return jsonEncode({
        'ok': false,
        'error_code': 'INTERNAL_ERROR',
        'message': 'Native engine returned null response pointer',
      });
    }
    try {
      return respPtr.toDartString();
    } finally {
      freeString(respPtr);
    }
  } finally {
    calloc.free(reqPtr);
  }
}

/// Cross-platform Dart FFI bridge to native Rust `prism_archiver_ffi` library.
class PrismFfi {
  static DynamicLibrary? _lib;
  static _AbiVersionDart? _abiVersion;
  static _EngineVersionDart? _engineVersion;
  static _GetProgressDart? _getProgress;
  static _CancelDart? _cancel;

  static void _ensureLoaded() {
    if (_lib != null) return;
    final lib = _openLibrary();
    _abiVersion = lib.lookupFunction<_AbiVersionNative, _AbiVersionDart>(
      'prism_archiver_abi_version',
    );
    _engineVersion =
        lib.lookupFunction<_EngineVersionNative, _EngineVersionDart>(
      'prism_archiver_engine_version',
    );
    _getProgress = lib.lookupFunction<_GetProgressNative, _GetProgressDart>(
      'prism_archiver_get_progress',
    );
    _cancel = lib.lookupFunction<_CancelNative, _CancelDart>(
      'prism_archiver_cancel',
    );
    _lib = lib;
  }

  static bool get isAvailable {
    try {
      _ensureLoaded();
      return (_abiVersion?.call() ?? 0) >= 100;
    } catch (_) {
      return false;
    }
  }

  static int get abiVersion {
    _ensureLoaded();
    return _abiVersion!();
  }

  static String get engineVersion {
    try {
      _ensureLoaded();
      final ptr = _engineVersion!();
      return ptr == nullptr ? 'PRISM Native Engine' : ptr.toDartString();
    } catch (_) {
      return 'Native library unavailable';
    }
  }

  static ProgressSnapshot readProgress() {
    try {
      _ensureLoaded();
      final donePtr = calloc<Uint64>();
      final totalPtr = calloc<Uint64>();
      final phasePtr = calloc<Uint32>();
      try {
        _getProgress!(donePtr, totalPtr, phasePtr);
        return ProgressSnapshot(
          doneBytes: donePtr.value,
          totalBytes: totalPtr.value,
          phase: phasePtr.value,
        );
      } finally {
        calloc.free(donePtr);
        calloc.free(totalPtr);
        calloc.free(phasePtr);
      }
    } catch (_) {
      return const ProgressSnapshot(doneBytes: 0, totalBytes: 0, phase: 0);
    }
  }

  static void cancelOperation() {
    try {
      _ensureLoaded();
      _cancel!();
    } catch (_) {}
  }

  static Future<Map<String, dynamic>> _callAsync(
    Map<String, dynamic> req,
  ) async {
    final encoded = jsonEncode(req);
    final rawResp = await Isolate.run(() => _invokeNativeSync(encoded));
    final parsed = jsonDecode(rawResp) as Map<String, dynamic>;
    if (parsed['ok'] != true) {
      throw PrismFfiException(
        parsed['error_code'] as String? ?? 'INTERNAL_ERROR',
        parsed['message'] as String? ?? 'Unknown native error',
      );
    }
    return parsed['data'] as Map<String, dynamic>;
  }

  static Future<CreateResult> createArchive({
    required List<String> inputPaths,
    required String outputPath,
    String format = 'prism',
    int level = 3,
    bool solid = true,
    String? password,
  }) async {
    final data = await _callAsync({
      'op': 'create',
      'input_paths': inputPaths,
      'output_path': outputPath,
      'format': format,
      'level': level,
      'solid': solid,
      if (password != null && password.isNotEmpty) 'password': password,
    });
    return CreateResult.fromJson(data);
  }

  static Future<ArchiveInspection> inspectArchive({
    required String archivePath,
    String? password,
  }) async {
    final data = await _callAsync({
      'op': 'inspect',
      'archive_path': archivePath,
      if (password != null && password.isNotEmpty) 'password': password,
    });
    return ArchiveInspection.fromJson(data);
  }

  static Future<ExtractResult> extractArchive({
    required String archivePath,
    required String outputDir,
    String? password,
    List<String>? selectedEntries,
  }) async {
    final data = await _callAsync({
      'op': 'extract',
      'archive_path': archivePath,
      'output_dir': outputDir,
      if (password != null && password.isNotEmpty) 'password': password,
      if (selectedEntries != null && selectedEntries.isNotEmpty)
        'selected_entries': selectedEntries,
    });
    return ExtractResult.fromJson(data);
  }

  static Future<VerifyResult> verifyArchive({
    required String archivePath,
    String? password,
  }) async {
    final data = await _callAsync({
      'op': 'verify',
      'archive_path': archivePath,
      if (password != null && password.isNotEmpty) 'password': password,
    });
    return VerifyResult.fromJson(data);
  }

  static Future<BenchmarkResult> runBenchmark({
    List<String> inputPaths = const [],
  }) async {
    final data = await _callAsync({
      'op': 'benchmark',
      'input_paths': inputPaths,
    });
    return BenchmarkResult.fromJson(data);
  }
}
