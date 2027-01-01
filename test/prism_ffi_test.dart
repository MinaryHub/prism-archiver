import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:prism_archiver/ffi/prism_ffi.dart';
import 'package:prism_archiver/main.dart';
import 'package:prism_archiver/models/archive_models.dart';

void main() {
  test('Dart FFI loads native libprism_archiver_ffi and round-trips encrypted .prism', () async {
    expect(PrismFfi.isAvailable, isTrue);
    expect(PrismFfi.abiVersion, equals(100));
    expect(PrismFfi.engineVersion, contains('prism-codec 1.1.0'));

    final tmp = await Directory.systemTemp.createTemp('prism_dart_ffi_test_');
    try {
      final srcDir = Directory('${tmp.path}/샘플데이터');
      await srcDir.create(recursive: true);
      final fileA = File('${srcDir.path}/문서.txt');
      final fileB = File('${srcDir.path}/sensor.csv');
      final textA = List.generate(300, (i) => '라인 $i: PRISM Dart FFI 테스트').join('\n');
      final textB = List.generate(300, (i) => '170000$i,S01,${20.0 + i * 0.05},OK').join('\n');
      await fileA.writeAsString(textA);
      await fileB.writeAsString(textB);

      final archivePath = '${tmp.path}/out.prism';
      final created = await PrismFfi.createArchive(
        inputPaths: [srcDir.path],
        outputPath: archivePath,
        format: 'prism',
        level: 3,
        solid: true,
        password: 'MyPrismPassword#2027',
      );
      expect(created.encrypted, isTrue);
      expect(created.fileCount, equals(2));
      expect(created.compressedSize, lessThan(created.originalSize));

      // Without password -> PASSWORD_REQUIRED
      await expectLater(
        PrismFfi.inspectArchive(archivePath: archivePath),
        throwsA(isA<PrismFfiException>().having((e) => e.errorCode, 'code', 'PASSWORD_REQUIRED')),
      );

      // With password -> returns entries & PRISM block telemetry
      final info = await PrismFfi.inspectArchive(
        archivePath: archivePath,
        password: 'MyPrismPassword#2027',
      );
      expect(info.format, equals('prism'));
      expect(info.encrypted, isTrue);
      expect(info.blocks, isNotEmpty);

      // Verify integrity
      final verified = await PrismFfi.verifyArchive(
        archivePath: archivePath,
        password: 'MyPrismPassword#2027',
      );
      expect(verified.ok, isTrue);

      // Extract and compare byte-for-byte
      final outDir = Directory('${tmp.path}/extracted');
      final extracted = await PrismFfi.extractArchive(
        archivePath: archivePath,
        outputDir: outDir.path,
        password: 'MyPrismPassword#2027',
      );
      expect(extracted.extractedFiles, equals(2));
      expect(await File('${outDir.path}/샘플데이터/문서.txt').readAsString(), equals(textA));
      expect(await File('${outDir.path}/샘플데이터/sensor.csv').readAsString(), equals(textB));
    } finally {
      await tmp.delete(recursive: true);
    }
  });

  testWidgets('PRISM Archiver minimalist UI renders and toggles Dark/Light theme', (tester) async {
    await tester.pumpWidget(const PrismArchiverApp(enableAutoUpdateCheck: false));
    await tester.pumpAndSettle();
    expect(find.text('PRISM'), findsOneWidget);
    expect(find.text('파일 또는 폴더 추가'), findsOneWidget);
    expect(find.text('압축하기'), findsOneWidget);

    // Toggle Dark -> Light theme cleanly without errors
    await tester.tap(find.byTooltip('라이트 모드'));
    await tester.pumpAndSettle();
    expect(find.byTooltip('다크 모드'), findsOneWidget);
  });
}
