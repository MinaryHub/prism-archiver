// Data models returned by the native Rust PRISM Archiver FFI engine.

class ArchiveEntryInfo {
  final String path;
  final bool isDir;
  final int size;
  final int compressedSize;
  final int mtimeUnix;
  final int unixMode;
  final int crc32;

  const ArchiveEntryInfo({
    required this.path,
    required this.isDir,
    required this.size,
    required this.compressedSize,
    required this.mtimeUnix,
    required this.unixMode,
    required this.crc32,
  });

  factory ArchiveEntryInfo.fromJson(Map<String, dynamic> j) {
    return ArchiveEntryInfo(
      path: j['path'] as String? ?? '',
      isDir: j['is_dir'] as bool? ?? false,
      size: (j['size'] as num?)?.toInt() ?? 0,
      compressedSize: (j['compressed_size'] as num?)?.toInt() ?? 0,
      mtimeUnix: (j['mtime_unix'] as num?)?.toInt() ?? 0,
      unixMode: (j['unix_mode'] as num?)?.toInt() ?? 0,
      crc32: (j['crc32'] as num?)?.toInt() ?? 0,
    );
  }

  String get crcHex => crc32.toRadixString(16).padLeft(8, '0');
}

class BlockTelemetry {
  final int index;
  final String? entryName;
  final int rawSize;
  final int compressedSize;
  final double bpb;
  final String transform;
  final String backend;
  final int streams;
  final String crc32;

  const BlockTelemetry({
    required this.index,
    this.entryName,
    required this.rawSize,
    required this.compressedSize,
    required this.bpb,
    required this.transform,
    required this.backend,
    required this.streams,
    required this.crc32,
  });

  factory BlockTelemetry.fromJson(Map<String, dynamic> j) {
    return BlockTelemetry(
      index: (j['index'] as num?)?.toInt() ?? 0,
      entryName: j['entry_name'] as String?,
      rawSize: (j['raw_size'] as num?)?.toInt() ?? 0,
      compressedSize: (j['compressed_size'] as num?)?.toInt() ?? 0,
      bpb: (j['bpb'] as num?)?.toDouble() ?? 0.0,
      transform: j['transform'] as String? ?? 'Raw',
      backend: j['backend'] as String? ?? 'RawPassthrough',
      streams: (j['streams'] as num?)?.toInt() ?? 1,
      crc32: j['crc32'] as String? ?? '00000000',
    );
  }
}

class ArchiveInspection {
  final String archivePath;
  final String format;
  final int version;
  final int level;
  final bool solid;
  final bool encrypted;
  final int fileCount;
  final int dirCount;
  final int originalSize;
  final int compressedSize;
  final double ratio;
  final double bpb;
  final String frameHash;
  final List<ArchiveEntryInfo> entries;
  final List<BlockTelemetry> blocks;

  const ArchiveInspection({
    required this.archivePath,
    required this.format,
    required this.version,
    required this.level,
    required this.solid,
    required this.encrypted,
    required this.fileCount,
    required this.dirCount,
    required this.originalSize,
    required this.compressedSize,
    required this.ratio,
    required this.bpb,
    required this.frameHash,
    required this.entries,
    required this.blocks,
  });

  factory ArchiveInspection.fromJson(Map<String, dynamic> j) {
    final entriesList = (j['entries'] as List<dynamic>? ?? const [])
        .map((e) => ArchiveEntryInfo.fromJson(e as Map<String, dynamic>))
        .toList();
    final blocksList = (j['blocks'] as List<dynamic>? ?? const [])
        .map((b) => BlockTelemetry.fromJson(b as Map<String, dynamic>))
        .toList();
    return ArchiveInspection(
      archivePath: j['archive_path'] as String? ?? '',
      format: j['format'] as String? ?? 'prism',
      version: (j['version'] as num?)?.toInt() ?? 1,
      level: (j['level'] as num?)?.toInt() ?? 3,
      solid: j['solid'] as bool? ?? false,
      encrypted: j['encrypted'] as bool? ?? false,
      fileCount: (j['file_count'] as num?)?.toInt() ?? 0,
      dirCount: (j['dir_count'] as num?)?.toInt() ?? 0,
      originalSize: (j['original_size'] as num?)?.toInt() ?? 0,
      compressedSize: (j['compressed_size'] as num?)?.toInt() ?? 0,
      ratio: (j['ratio'] as num?)?.toDouble() ?? 1.0,
      bpb: (j['bpb'] as num?)?.toDouble() ?? 0.0,
      frameHash: j['frame_hash'] as String? ?? '',
      entries: entriesList,
      blocks: blocksList,
    );
  }
}

class CreateResult {
  final String outputPath;
  final String format;
  final int level;
  final bool solid;
  final bool encrypted;
  final int fileCount;
  final int dirCount;
  final int originalSize;
  final int compressedSize;
  final double ratio;
  final double bpb;
  final double elapsedSecs;
  final double speedMbps;

  const CreateResult({
    required this.outputPath,
    required this.format,
    required this.level,
    required this.solid,
    required this.encrypted,
    required this.fileCount,
    required this.dirCount,
    required this.originalSize,
    required this.compressedSize,
    required this.ratio,
    required this.bpb,
    required this.elapsedSecs,
    required this.speedMbps,
  });

  factory CreateResult.fromJson(Map<String, dynamic> j) {
    return CreateResult(
      outputPath: j['output_path'] as String? ?? '',
      format: j['format'] as String? ?? 'prism',
      level: (j['level'] as num?)?.toInt() ?? 3,
      solid: j['solid'] as bool? ?? false,
      encrypted: j['encrypted'] as bool? ?? false,
      fileCount: (j['file_count'] as num?)?.toInt() ?? 0,
      dirCount: (j['dir_count'] as num?)?.toInt() ?? 0,
      originalSize: (j['original_size'] as num?)?.toInt() ?? 0,
      compressedSize: (j['compressed_size'] as num?)?.toInt() ?? 0,
      ratio: (j['ratio'] as num?)?.toDouble() ?? 1.0,
      bpb: (j['bpb'] as num?)?.toDouble() ?? 0.0,
      elapsedSecs: (j['elapsed_secs'] as num?)?.toDouble() ?? 0.0,
      speedMbps: (j['speed_mbps'] as num?)?.toDouble() ?? 0.0,
    );
  }
}

class ExtractResult {
  final String outputDir;
  final String format;
  final int extractedFiles;
  final int extractedDirs;
  final int extractedBytes;
  final double elapsedSecs;
  final double speedMbps;
  final List<String> extractedPaths;

  const ExtractResult({
    required this.outputDir,
    required this.format,
    required this.extractedFiles,
    required this.extractedDirs,
    required this.extractedBytes,
    required this.elapsedSecs,
    required this.speedMbps,
    required this.extractedPaths,
  });

  factory ExtractResult.fromJson(Map<String, dynamic> j) {
    return ExtractResult(
      outputDir: j['output_dir'] as String? ?? '',
      format: j['format'] as String? ?? 'prism',
      extractedFiles: (j['extracted_files'] as num?)?.toInt() ?? 0,
      extractedDirs: (j['extracted_dirs'] as num?)?.toInt() ?? 0,
      extractedBytes: (j['extracted_bytes'] as num?)?.toInt() ?? 0,
      elapsedSecs: (j['elapsed_secs'] as num?)?.toDouble() ?? 0.0,
      speedMbps: (j['speed_mbps'] as num?)?.toDouble() ?? 0.0,
      extractedPaths: (j['extracted_paths'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(),
    );
  }
}

class VerifyResult {
  final String archivePath;
  final String format;
  final int verifiedFiles;
  final int verifiedBytes;
  final double elapsedSecs;
  final bool ok;
  final String message;

  const VerifyResult({
    required this.archivePath,
    required this.format,
    required this.verifiedFiles,
    required this.verifiedBytes,
    required this.elapsedSecs,
    required this.ok,
    required this.message,
  });

  factory VerifyResult.fromJson(Map<String, dynamic> j) {
    return VerifyResult(
      archivePath: j['archive_path'] as String? ?? '',
      format: j['format'] as String? ?? 'prism',
      verifiedFiles: (j['verified_files'] as num?)?.toInt() ?? 0,
      verifiedBytes: (j['verified_bytes'] as num?)?.toInt() ?? 0,
      elapsedSecs: (j['elapsed_secs'] as num?)?.toDouble() ?? 0.0,
      ok: j['ok'] as bool? ?? false,
      message: j['message'] as String? ?? '',
    );
  }
}

class BenchmarkRow {
  final String label;
  final String format;
  final int level;
  final int originalSize;
  final int compressedSize;
  final double ratio;
  final double bpb;
  final double compressSecs;
  final double decompressSecs;
  final double compressMbps;
  final double decompressMbps;
  final String winners;
  final bool verified;

  const BenchmarkRow({
    required this.label,
    required this.format,
    required this.level,
    required this.originalSize,
    required this.compressedSize,
    required this.ratio,
    required this.bpb,
    required this.compressSecs,
    required this.decompressSecs,
    required this.compressMbps,
    required this.decompressMbps,
    required this.winners,
    required this.verified,
  });

  factory BenchmarkRow.fromJson(Map<String, dynamic> j) {
    return BenchmarkRow(
      label: j['label'] as String? ?? '',
      format: j['format'] as String? ?? '',
      level: (j['level'] as num?)?.toInt() ?? 0,
      originalSize: (j['original_size'] as num?)?.toInt() ?? 0,
      compressedSize: (j['compressed_size'] as num?)?.toInt() ?? 0,
      ratio: (j['ratio'] as num?)?.toDouble() ?? 1.0,
      bpb: (j['bpb'] as num?)?.toDouble() ?? 0.0,
      compressSecs: (j['compress_secs'] as num?)?.toDouble() ?? 0.0,
      decompressSecs: (j['decompress_secs'] as num?)?.toDouble() ?? 0.0,
      compressMbps: (j['compress_mbps'] as num?)?.toDouble() ?? 0.0,
      decompressMbps: (j['decompress_mbps'] as num?)?.toDouble() ?? 0.0,
      winners: j['winners'] as String? ?? '',
      verified: j['verified'] as bool? ?? false,
    );
  }
}

class BenchmarkResult {
  final String sourceLabel;
  final int originalSize;
  final List<BenchmarkRow> rows;

  const BenchmarkResult({
    required this.sourceLabel,
    required this.originalSize,
    required this.rows,
  });

  factory BenchmarkResult.fromJson(Map<String, dynamic> j) {
    return BenchmarkResult(
      sourceLabel: j['source_label'] as String? ?? '',
      originalSize: (j['original_size'] as num?)?.toInt() ?? 0,
      rows: (j['rows'] as List<dynamic>? ?? const [])
          .map((e) => BenchmarkRow.fromJson(e as Map<String, dynamic>))
          .toList(),
    );
  }
}

class ProgressSnapshot {
  final int doneBytes;
  final int totalBytes;
  final int phase;

  const ProgressSnapshot({
    required this.doneBytes,
    required this.totalBytes,
    required this.phase,
  });

  double get fraction {
    if (totalBytes <= 0) return 0.0;
    return (doneBytes / totalBytes).clamp(0.0, 1.0);
  }
}

class PrismFfiException implements Exception {
  final String errorCode;
  final String message;

  const PrismFfiException(this.errorCode, this.message);

  @override
  String toString() => 'PrismFfiException($errorCode): $message';
}

String formatBytes(int bytes) {
  const kb = 1024.0;
  const mb = 1024.0 * 1024.0;
  const gb = 1024.0 * 1024.0 * 1024.0;
  final v = bytes.toDouble();
  if (v >= gb) return '${(v / gb).toStringAsFixed(2)} GiB';
  if (v >= mb) return '${(v / mb).toStringAsFixed(2)} MiB';
  if (v >= kb) return '${(v / kb).toStringAsFixed(2)} KiB';
  return '$bytes B';
}
