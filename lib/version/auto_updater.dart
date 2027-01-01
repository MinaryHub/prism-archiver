// Cross-platform GitHub Releases auto-updater with OS asset matching,
// SHA-256 checksum verification, and Android PackageInstaller integration.

import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';

import 'version_manager.dart';

enum PackageInstallStatus {
  started,
  permissionRequired,
  signatureMismatch,
  unsupported,
  failed,
}

class ReleaseAssetInfo {
  final String name;
  final String downloadUrl;
  final int sizeBytes;

  const ReleaseAssetInfo({
    required this.name,
    required this.downloadUrl,
    required this.sizeBytes,
  });

  String get sizeLabel =>
      '${(sizeBytes / (1024 * 1024)).toStringAsFixed(1)} MB';
}

class UpdateCheckResult {
  final bool success;
  final bool hasUpdate;
  final String currentVersion;
  final String latestVersion;
  final String releaseTitle;
  final String releaseNotes;
  final String releasePageUrl;
  final String publishedAt;
  final String platformLabel;
  final ReleaseAssetInfo? matchedAsset;
  final ReleaseAssetInfo? checksumAsset;
  final String? errorMessage;

  const UpdateCheckResult({
    required this.success,
    required this.hasUpdate,
    required this.currentVersion,
    required this.latestVersion,
    required this.releaseTitle,
    required this.releaseNotes,
    required this.releasePageUrl,
    required this.publishedAt,
    required this.platformLabel,
    this.matchedAsset,
    this.checksumAsset,
    this.errorMessage,
  });
}

class DownloadVerificationResult {
  final String? filePath;
  final bool sha256Verified;
  final String? actualSha256;
  final String? errorMessage;

  const DownloadVerificationResult({
    required this.filePath,
    required this.sha256Verified,
    this.actualSha256,
    this.errorMessage,
  });
}

class AutoUpdaterService {
  static const MethodChannel _androidChannel = MethodChannel(
    'com.minaryhub.prism_archiver/updater',
  );

  static bool get isAndroid => Platform.isAndroid;

  static String get currentPlatformLabel {
    if (Platform.isWindows) return 'Windows x64';
    if (Platform.isAndroid) return 'Android';
    if (Platform.isLinux) {
      if (Platform.environment.containsKey('APPIMAGE')) {
        return 'Linux x64 (AppImage)';
      }
      return 'Linux x64';
    }
    if (Platform.isMacOS) return 'macOS';
    return Platform.operatingSystem;
  }

  /// Selects the release asset matching the current operating system & packaging format.
  static ReleaseAssetInfo? matchAssetForCurrentOs(
    List<ReleaseAssetInfo> assets, {
    String? overrideOs,
    bool? isAppImage,
    bool? hasDpkg,
  }) {
    final os = overrideOs ?? Platform.operatingSystem;
    if (os == 'windows') {
      for (final a in assets) {
        final lower = a.name.toLowerCase();
        if (lower.contains('windows') && lower.endsWith('.exe')) return a;
      }
      for (final a in assets) {
        final lower = a.name.toLowerCase();
        if (lower.contains('windows') && lower.endsWith('.zip')) return a;
      }
      return null;
    }
    if (os == 'android') {
      for (final a in assets) {
        final lower = a.name.toLowerCase();
        if (lower.endsWith('.apk')) return a;
      }
      return null;
    }
    if (os == 'linux') {
      final runningAppImage =
          isAppImage ?? Platform.environment.containsKey('APPIMAGE');
      if (runningAppImage) {
        for (final a in assets) {
          if (a.name.toLowerCase().endsWith('.appimage')) return a;
        }
      }
      final dpkgPresent = hasDpkg ?? File('/usr/bin/dpkg').existsSync();
      if (dpkgPresent) {
        for (final a in assets) {
          if (a.name.toLowerCase().endsWith('.deb')) return a;
        }
      }
      for (final a in assets) {
        if (a.name.toLowerCase().endsWith('.appimage')) return a;
      }
      for (final a in assets) {
        final lower = a.name.toLowerCase();
        if (lower.contains('linux') && lower.endsWith('.tar.gz')) return a;
      }
      return null;
    }
    return null;
  }

  /// Parses standard `sha256sum` output (`<hex>  <filename>`) into a map of filename -> lowercase hex digest.
  static Map<String, String> parseSha256Sums(String content) {
    final map = <String, String>{};
    for (final rawLine in content.split('\n')) {
      final line = rawLine.trim();
      if (line.isEmpty || line.startsWith('#')) continue;
      final match = RegExp(r'^([0-9a-fA-F]{64})\s+\*?(.+)$').firstMatch(line);
      if (match != null) {
        final hash = match.group(1)!.toLowerCase();
        final file = match.group(2)!.trim();
        map[file] = hash;
      }
    }
    return map;
  }

  /// Parses raw GitHub `/releases/latest` JSON payload into an [UpdateCheckResult].
  static UpdateCheckResult parseReleaseJson(
    Map<String, dynamic> json, {
    String? overrideCurrentVersion,
    String? overrideOs,
    bool? isAppImage,
    bool? hasDpkg,
  }) {
    final currentStr = overrideCurrentVersion ?? AppVersionInfo.currentVersion;
    final rawTag = (json['tag_name'] as String?) ?? currentStr;
    final latestSemVer = SemVer.parse(rawTag);
    final currentSemVer = SemVer.parse(currentStr);

    final rawAssets = (json['assets'] as List<dynamic>?) ?? const [];
    final assets = rawAssets
        .whereType<Map<String, dynamic>>()
        .map(
          (a) => ReleaseAssetInfo(
            name: (a['name'] as String?) ?? '',
            downloadUrl: (a['browser_download_url'] as String?) ?? '',
            sizeBytes: ((a['size'] as num?) ?? 0).toInt(),
          ),
        )
        .where((a) => a.name.isNotEmpty && a.downloadUrl.isNotEmpty)
        .toList();

    ReleaseAssetInfo? checksumAsset;
    for (final a in assets) {
      if (a.name.toUpperCase() == 'SHA256SUMS.TXT') {
        checksumAsset = a;
        break;
      }
    }

    return UpdateCheckResult(
      success: true,
      hasUpdate: latestSemVer > currentSemVer,
      currentVersion: currentStr,
      latestVersion: latestSemVer.toString(),
      releaseTitle: (json['name'] as String?) ?? 'Release $rawTag',
      releaseNotes: (json['body'] as String?) ?? '',
      releasePageUrl:
          (json['html_url'] as String?) ?? AppVersionInfo.releasesWebUrl,
      publishedAt: (json['published_at'] as String?) ?? '',
      platformLabel: currentPlatformLabel,
      matchedAsset: matchAssetForCurrentOs(
        assets,
        overrideOs: overrideOs,
        isAppImage: isAppImage,
        hasDpkg: hasDpkg,
      ),
      checksumAsset: checksumAsset,
    );
  }

  /// Queries GitHub Releases API to check whether a newer release is available.
  static Future<UpdateCheckResult> checkForUpdate() async {
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 7);
    try {
      final req =
          await client.getUrl(Uri.parse(AppVersionInfo.latestReleaseApiUrl));
      req.headers.set('Accept', 'application/vnd.github+json');
      req.headers.set(
        'User-Agent',
        'PRISM-Archiver/${AppVersionInfo.currentVersion}',
      );
      final resp = await req.close();
      final body = await resp.transform(utf8.decoder).join();

      if (resp.statusCode != 200) {
        return UpdateCheckResult(
          success: false,
          hasUpdate: false,
          currentVersion: AppVersionInfo.currentVersion,
          latestVersion: AppVersionInfo.currentVersion,
          releaseTitle: '',
          releaseNotes: '',
          releasePageUrl: AppVersionInfo.releasesWebUrl,
          publishedAt: '',
          platformLabel: currentPlatformLabel,
          errorMessage: 'GitHub API error (HTTP ${resp.statusCode})',
        );
      }

      final jsonMap = jsonDecode(body) as Map<String, dynamic>;
      return parseReleaseJson(jsonMap);
    } catch (e) {
      return UpdateCheckResult(
        success: false,
        hasUpdate: false,
        currentVersion: AppVersionInfo.currentVersion,
        latestVersion: AppVersionInfo.currentVersion,
        releaseTitle: '',
        releaseNotes: '',
        releasePageUrl: AppVersionInfo.releasesWebUrl,
        publishedAt: '',
        platformLabel: currentPlatformLabel,
        errorMessage: 'Offline / network error: $e',
      );
    } finally {
      client.close(force: true);
    }
  }

  /// Downloads the OS-matched release asset with live progress and verifies
  /// its SHA-256 digest against `SHA256SUMS.txt` when available.
  static Future<DownloadVerificationResult> downloadAsset(
    ReleaseAssetInfo asset, {
    ReleaseAssetInfo? checksumAsset,
    void Function(double progress)? onProgress,
  }) async {
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 15);
    File? outFile;
    try {
      // Optionally fetch SHA256SUMS.txt first
      String? expectedHash;
      if (checksumAsset != null) {
        try {
          final sumReq = await client.getUrl(Uri.parse(checksumAsset.downloadUrl));
          sumReq.headers.set(
            'User-Agent',
            'PRISM-Archiver/${AppVersionInfo.currentVersion}',
          );
          final sumResp = await sumReq.close();
          if (sumResp.statusCode >= 200 && sumResp.statusCode < 300) {
            final text = await sumResp.transform(utf8.decoder).join();
            expectedHash = parseSha256Sums(text)[asset.name];
          }
        } catch (_) {}
      }

      final dir = await _updatesDirectory();
      final outPath = '${dir.path}${Platform.pathSeparator}${asset.name}';
      outFile = File(outPath);

      final req = await client.getUrl(Uri.parse(asset.downloadUrl));
      req.headers.set(
        'User-Agent',
        'PRISM-Archiver/${AppVersionInfo.currentVersion}',
      );
      final resp = await req.close();
      if (resp.statusCode < 200 || resp.statusCode >= 300) {
        return DownloadVerificationResult(
          filePath: null,
          sha256Verified: false,
          errorMessage: 'Download failed (HTTP ${resp.statusCode})',
        );
      }

      final total = resp.contentLength > 0 ? resp.contentLength : asset.sizeBytes;
      int received = 0;
      final sink = outFile.openWrite();
      await for (final chunk in resp) {
        sink.add(chunk);
        received += chunk.length;
        if (total > 0 && onProgress != null) {
          onProgress((received / total).clamp(0.0, 0.96));
        }
      }
      await sink.flush();
      await sink.close();

      if (received <= 0) {
        if (await outFile.exists()) await outFile.delete();
        return const DownloadVerificationResult(
          filePath: null,
          sha256Verified: false,
          errorMessage: 'Empty download received.',
        );
      }

      // APK header validation ('PK\x03\x04')
      if (asset.name.toLowerCase().endsWith('.apk')) {
        final header = await outFile.openRead(0, 4).fold<List<int>>(
          <int>[],
          (acc, c) => acc..addAll(c),
        );
        final validZip = header.length >= 4 &&
            header[0] == 0x50 &&
            header[1] == 0x4B &&
            header[2] == 0x03 &&
            header[3] == 0x04;
        if (!validZip) {
          if (await outFile.exists()) await outFile.delete();
          return const DownloadVerificationResult(
            filePath: null,
            sha256Verified: false,
            errorMessage: 'Invalid APK header.',
          );
        }
      }

      // Compute SHA-256 of downloaded file
      final digest = await sha256.bind(outFile.openRead()).first;
      final actualHex = digest.toString().toLowerCase();
      bool verified = false;
      if (expectedHash != null) {
        if (actualHex != expectedHash) {
          if (await outFile.exists()) await outFile.delete();
          return DownloadVerificationResult(
            filePath: null,
            sha256Verified: false,
            actualSha256: actualHex,
            errorMessage: 'SHA-256 mismatch! Expected $expectedHash, got $actualHex',
          );
        }
        verified = true;
      }

      onProgress?.call(1.0);
      return DownloadVerificationResult(
        filePath: outPath,
        sha256Verified: verified,
        actualSha256: actualHex,
      );
    } catch (e) {
      if (outFile != null && await outFile.exists()) {
        try {
          await outFile.delete();
        } catch (_) {}
      }
      return DownloadVerificationResult(
        filePath: null,
        sha256Verified: false,
        errorMessage: e.toString(),
      );
    } finally {
      client.close(force: true);
    }
  }

  static Future<PackageInstallStatus> installDownloadedPackage(
    String filePath,
  ) async {
    if (Platform.isAndroid) {
      try {
        final status = await _androidChannel.invokeMethod<String>(
          'installApk',
          {'path': filePath},
        );
        if (status == 'started') return PackageInstallStatus.started;
        if (status == 'permission_required') {
          return PackageInstallStatus.permissionRequired;
        }
        if (status == 'signature_mismatch') {
          return PackageInstallStatus.signatureMismatch;
        }
        return PackageInstallStatus.failed;
      } catch (_) {
        return PackageInstallStatus.failed;
      }
    }
    if (Platform.isLinux && filePath.toLowerCase().endsWith('.appimage')) {
      try {
        await Process.run('chmod', ['+x', filePath]);
      } catch (_) {}
    }
    final opened = await openLocation(filePath);
    return opened ? PackageInstallStatus.started : PackageInstallStatus.failed;
  }

  static Future<bool> requestUninstallSelf() async {
    if (!Platform.isAndroid) return false;
    try {
      final ok = await _androidChannel.invokeMethod<bool>('uninstallSelf');
      return ok ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> openLocation(String target) async {
    try {
      if (Platform.isAndroid) {
        if (target.startsWith('http://') || target.startsWith('https://')) {
          final opened = await _androidChannel.invokeMethod<bool>(
            'openUrl',
            {'url': target},
          );
          return opened ?? false;
        }
        if (target.toLowerCase().endsWith('.apk')) {
          final status = await installDownloadedPackage(target);
          return status == PackageInstallStatus.started;
        }
        return false;
      }
      if (Platform.isWindows) {
        await Process.start('cmd', ['/c', 'start', '', target]);
        return true;
      } else if (Platform.isMacOS) {
        await Process.start('open', [target]);
        return true;
      } else if (Platform.isLinux) {
        await Process.start('xdg-open', [target]);
        return true;
      }
      return false;
    } catch (_) {
      return false;
    }
  }

  static Future<Directory> _updatesDirectory() async {
    Directory dir;
    if (Platform.isAndroid) {
      String? nativeDir;
      try {
        nativeDir = await _androidChannel.invokeMethod<String>('getUpdatesDir');
      } catch (_) {
        nativeDir = null;
      }
      if (nativeDir != null && nativeDir.isNotEmpty) {
        dir = Directory(nativeDir);
      } else {
        dir = Directory('${Directory.systemTemp.path}/PRISM_Archiver_Updates');
      }
    } else {
      final home =
          Platform.environment['HOME'] ?? Platform.environment['USERPROFILE'];
      if (home != null && home.isNotEmpty) {
        dir = Directory('$home${Platform.pathSeparator}PRISM_Archiver_Updates');
      } else {
        dir = Directory(
          '${Directory.systemTemp.path}${Platform.pathSeparator}PRISM_Archiver_Updates',
        );
      }
    }
    if (!await dir.exists()) {
      await dir.create(recursive: true);
    }
    return dir;
  }
}
