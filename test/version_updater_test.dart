import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:prism_archiver/l10n/strings.dart';
import 'package:prism_archiver/ui/version_dialog.dart';
import 'package:prism_archiver/version/auto_updater.dart';
import 'package:prism_archiver/version/version_manager.dart';

void main() {
  test('SemVer parses prefixes, build metadata, and compares properly', () {
    expect(SemVer.parse('v1.1.0') > SemVer.parse('1.0.0'), isTrue);
    expect(SemVer.parse('1.1.0') == SemVer.parse('v1.1.0+2'), isTrue);
    expect(SemVer.parse('2.0.0') > SemVer.parse('2.0.0-beta.1'), isTrue);
    expect(SemVer.parse('1.0.1') > SemVer.parse('1.0.0'), isTrue);
    expect(SemVer.parse('1.0.0') < SemVer.parse('1.0.1'), isTrue);
  });

  test('AutoUpdaterService matches OS-specific release assets and parses SHA256SUMS', () {
    final mockRelease = {
      'tag_name': 'v1.2.0',
      'name': 'PRISM Archiver v1.2.0',
      'body': 'Release notes',
      'html_url': 'https://github.com/MinaryHub/prism-archiver/releases/tag/v1.2.0',
      'published_at': '2027-01-02T00:00:00Z',
      'assets': [
        {
          'name': 'PRISM-Archiver-1.2.0-windows-x64-setup.exe',
          'browser_download_url': 'https://example.com/win.exe',
          'size': 12000000,
        },
        {
          'name': 'PRISM-Archiver-1.2.0-linux-amd64.deb',
          'browser_download_url': 'https://example.com/linux.deb',
          'size': 9500000,
        },
        {
          'name': 'PRISM-Archiver-1.2.0-linux-x86_64.AppImage',
          'browser_download_url': 'https://example.com/linux.AppImage',
          'size': 11500000,
        },
        {
          'name': 'PRISM-Archiver-1.2.0-android.apk',
          'browser_download_url': 'https://example.com/android.apk',
          'size': 52000000,
        },
        {
          'name': 'PRISM-Archiver-1.2.0-android-playstore.aab',
          'browser_download_url': 'https://example.com/android.aab',
          'size': 49000000,
        },
        {
          'name': 'SHA256SUMS.txt',
          'browser_download_url': 'https://example.com/SHA256SUMS.txt',
          'size': 640,
        },
      ],
    };

    final win = AutoUpdaterService.parseReleaseJson(
      mockRelease,
      overrideCurrentVersion: '1.1.0',
      overrideOs: 'windows',
    );
    expect(win.hasUpdate, isTrue);
    expect(win.matchedAsset?.name, equals('PRISM-Archiver-1.2.0-windows-x64-setup.exe'));
    expect(win.checksumAsset?.name, equals('SHA256SUMS.txt'));

    final linDeb = AutoUpdaterService.parseReleaseJson(
      mockRelease,
      overrideCurrentVersion: '1.1.0',
      overrideOs: 'linux',
      isAppImage: false,
      hasDpkg: true,
    );
    expect(linDeb.matchedAsset?.name, equals('PRISM-Archiver-1.2.0-linux-amd64.deb'));

    final linAppImg = AutoUpdaterService.parseReleaseJson(
      mockRelease,
      overrideCurrentVersion: '1.1.0',
      overrideOs: 'linux',
      isAppImage: true,
      hasDpkg: true,
    );
    expect(linAppImg.matchedAsset?.name, equals('PRISM-Archiver-1.2.0-linux-x86_64.AppImage'));

    final android = AutoUpdaterService.parseReleaseJson(
      mockRelease,
      overrideCurrentVersion: '1.1.0',
      overrideOs: 'android',
    );
    expect(android.matchedAsset?.name, equals('PRISM-Archiver-1.2.0-android.apk'));

    final sums = AutoUpdaterService.parseSha256Sums(
      'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  PRISM-Archiver-1.2.0-linux-amd64.deb\n'
      'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *PRISM-Archiver-1.2.0-android.apk\n',
    );
    expect(sums['PRISM-Archiver-1.2.0-linux-amd64.deb'], equals('a' * 64));
    expect(sums['PRISM-Archiver-1.2.0-android.apk'], equals('b' * 64));
  });

  testWidgets('VersionUpdateDialog renders Auto Update, Changelog, and Engine Specs tabs',
      (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(
          body: VersionUpdateDialog(
            s: AppStrings(true),
            embedded: true,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('버전 및 자동 업데이트'), findsOneWidget);
    expect(find.text('업데이트 확인'), findsOneWidget);

    await tester.tap(find.text('변경 이력'));
    await tester.pumpAndSettle();
    expect(find.text('v1.2.0'), findsOneWidget);
    expect(find.text('v1.1.0'), findsOneWidget);
    expect(find.text('v1.0.0'), findsOneWidget);

    await tester.tap(find.text('규격'));
    await tester.pumpAndSettle();
    expect(find.textContaining('AES-256-GCM'), findsOneWidget);
  });
}
