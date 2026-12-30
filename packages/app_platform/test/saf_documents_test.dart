// Platform contract tests for the Android Storage Access Framework adapter (ADR-046).
// They check the Dart side against the channel contract with a mocked channel and a
// fake document store. They do not prove real-device behaviour: the Hardware
// Validation Backlog (docs/roadmap/AUTONOMOUS_EXECUTION_STATUS.md) lists that run.

import 'dart:io';

import 'package:app_platform/app_platform.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// An in-memory document provider: uri → bytes, with switches for failures.
final class FakeDocuments implements DocumentChannel {
  final Map<String, List<int>> files = {};
  final List<String> writes = [];
  DocumentRef? nextOpen;
  DocumentRef? nextCreate;
  FileAccessError? failRead;
  FileAccessError? failWrite;

  @override
  Future<DocumentRef?> open({required List<String> mimeTypes}) async =>
      nextOpen;

  @override
  Future<DocumentRef?> create({
    required String name,
    required String mimeType,
  }) async {
    final ref = nextCreate;
    if (ref != null) files.putIfAbsent(ref.uri, () => []);
    return ref;
  }

  @override
  Future<Uint8List> read(String uri) async {
    if (failRead != null) throw failRead!;
    final bytes = files[uri];
    if (bytes == null) throw const FileAccessError('not-found', 'gone');
    return Uint8List.fromList(bytes);
  }

  /// Writes that fail after truncating the document, as mode "wt" can (ADR-044 F2).
  int failingWrites = 0;

  /// The next read-back returns this instead of the content (a provider that lost
  /// part of a write).
  List<int>? corruptRead;

  @override
  Future<void> write(String uri, List<int> bytes) async {
    if (failWrite != null) throw failWrite!;
    if (failingWrites > 0) {
      failingWrites--;
      files[uri] = [];
      throw const FileAccessError('io', 'disk full');
    }
    writes.add(uri);
    files[uri] = List.of(bytes);
  }
}

/// [FakeDocuments] whose read-back right after a write is corrupted once.
final class CorruptingDocuments extends FakeDocuments {
  bool armed = false;

  @override
  Future<void> write(String uri, List<int> bytes) async {
    await super.write(uri, bytes);
    armed = corruptRead != null;
  }

  @override
  Future<Uint8List> read(String uri) async {
    if (armed) {
      armed = false;
      final bad = corruptRead!;
      corruptRead = null;
      return Uint8List.fromList(bad);
    }
    return super.read(uri);
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory temp;
  late FakeDocuments docs;
  late SafFileDialogs dialogs;

  setUp(() async {
    temp = await Directory.systemTemp.createTemp('saf_test');
    docs = FakeDocuments();
    dialogs = SafFileDialogs(
      channel: docs,
      workDirectory: () async => temp.path,
    );
  });
  tearDown(() => temp.delete(recursive: true));

  const song = DocumentRef(
    uri: 'content://docs/song',
    name: 'Song.giproj',
    writable: true,
  );

  group('SafFileDialogs', () {
    test('cancelling every picker returns null and writes nothing', () async {
      expect(await dialogs.pickProjectToOpen(), isNull);
      expect(
        await dialogs.pickProjectToSave(suggestedName: 'a.giproj'),
        isNull,
      );
      expect(await dialogs.pickMidiToImport(), isNull);
      expect(await dialogs.savePdf([1], suggestedName: 'a.pdf'), isNull);
      expect(await dialogs.pickGuitarProToSave(suggestedName: 'a.gp5'), isNull);
      expect(docs.writes, isEmpty);
    });

    test('open copies the document to a working file named like it', () async {
      docs.files[song.uri] = [1, 2, 3];
      docs.nextOpen = song;
      final path = await dialogs.pickProjectToOpen();
      expect(path, isNotNull);
      expect(path!.endsWith('Song.giproj'), isTrue);
      expect(await File(path).readAsBytes(), [1, 2, 3]);
      expect(dialogs.originOf(path), same(song));
    });

    test('a file that is not a project is refused before reading', () async {
      docs.nextOpen = const DocumentRef(
        uri: 'content://docs/x',
        name: 'photo.jpg',
        writable: true,
      );
      await expectLater(
        dialogs.pickProjectToOpen(),
        throwsA(
          isA<FileAccessError>().having((e) => e.code, 'code', 'invalid-uri'),
        ),
      );
    });

    test(
      'save writes the working copy back and overwrites the old content',
      () async {
        docs.files[song.uri] = [1];
        docs.nextOpen = song;
        final path = (await dialogs.pickProjectToOpen())!;
        await File(path).writeAsBytes([9, 9]);
        await dialogs.saved(path);
        expect(docs.files[song.uri], [9, 9]);
        await File(path).writeAsBytes([7]);
        await dialogs.saved(path);
        expect(docs.files[song.uri], [7]);
        expect(docs.writes, [song.uri, song.uri]);
      },
    );

    test(
      'save as creates the document and writes it after the core saved',
      () async {
        docs.nextCreate = const DocumentRef(
          uri: 'content://docs/new',
          name: 'Untitled (1).giproj',
          writable: true,
        );
        final path = (await dialogs.pickProjectToSave(
          suggestedName: 'Untitled.giproj',
        ))!;
        // The provider renamed the document; the working copy follows its name.
        expect(path.endsWith('Untitled (1).giproj'), isTrue);
        await File(path).writeAsBytes([4, 2]);
        await dialogs.saved(path);
        expect(docs.files['content://docs/new'], [4, 2]);
      },
    );

    test('a read-only document is reported, not silently skipped', () async {
      docs.files['content://docs/ro'] = [1];
      docs.nextOpen = const DocumentRef(
        uri: 'content://docs/ro',
        name: 'Shared.giproj',
        writable: false,
      );
      final path = (await dialogs.pickProjectToOpen())!;
      await expectLater(
        dialogs.saved(path),
        throwsA(
          isA<FileAccessError>().having((e) => e.code, 'code', 'read-only'),
        ),
      );
      expect(docs.writes, isEmpty);
    });

    test('failed reads and writes surface as FileAccessError', () async {
      docs.nextOpen = song;
      docs.failRead = const FileAccessError('permission-denied', 'revoked');
      await expectLater(
        dialogs.pickProjectToOpen(),
        throwsA(
          isA<FileAccessError>().having(
            (e) => e.code,
            'code',
            'permission-denied',
          ),
        ),
      );
      docs.failRead = null;
      docs.files[song.uri] = [1];
      final path = (await dialogs.pickProjectToOpen())!;
      docs.failWrite = const FileAccessError('io', 'disk full');
      await expectLater(dialogs.saved(path), throwsA(isA<FileAccessError>()));
    });

    test(
      'F2: a write that fails after truncating leaves the original',
      () async {
        docs.files[song.uri] = [1, 2, 3];
        docs.nextOpen = song;
        final path = (await dialogs.pickProjectToOpen())!;
        await File(path).writeAsBytes([9, 9, 9, 9]);
        docs.failingWrites = 1;
        await expectLater(
          dialogs.saved(path),
          throwsA(
            isA<FileAccessError>().having(
              (e) => e.message,
              'message',
              contains('left as it was'),
            ),
          ),
        );
        expect(docs.files[song.uri], [1, 2, 3]);
        // The working copy keeps the edit for another try or Save As.
        expect(await File(path).readAsBytes(), [9, 9, 9, 9]);
      },
    );

    test('F2: a read-back that differs restores the original', () async {
      final corrupting = CorruptingDocuments();
      final d = SafFileDialogs(
        channel: corrupting,
        workDirectory: () async => temp.path,
      );
      corrupting.files[song.uri] = [1, 2, 3];
      corrupting.nextOpen = song;
      final path = (await d.pickProjectToOpen())!;
      await File(path).writeAsBytes([9, 9]);
      corrupting.corruptRead = [9];
      await expectLater(d.saved(path), throwsA(isA<FileAccessError>()));
      expect(corrupting.files[song.uri], [1, 2, 3]);
    });

    test('F2: when the restore fails too, the message says so', () async {
      docs.files[song.uri] = [1];
      docs.nextOpen = song;
      final path = (await dialogs.pickProjectToOpen())!;
      docs.failingWrites = 2;
      await expectLater(
        dialogs.saved(path),
        throwsA(
          isA<FileAccessError>().having(
            (e) => e.message,
            'message',
            contains('could not be put back'),
          ),
        ),
      );
    });

    test('F5: a document larger than the limit is refused unread', () async {
      docs.nextOpen = const DocumentRef(
        uri: 'content://docs/huge',
        name: 'Huge.giproj',
        writable: true,
        size: maxDocumentBytes + 1,
      );
      await expectLater(
        dialogs.pickProjectToOpen(),
        throwsA(
          isA<FileAccessError>().having((e) => e.code, 'code', 'too-large'),
        ),
      );
      docs.nextOpen = const DocumentRef(
        uri: 'content://docs/huge',
        name: 'huge.mid',
        writable: false,
        size: maxDocumentBytes + 1,
      );
      await expectLater(
        dialogs.pickMidiToImport(),
        throwsA(isA<FileAccessError>()),
      );
    });

    test('a path the dialogs did not hand out is not synced', () async {
      await dialogs.saved('${temp.path}/elsewhere.giproj');
      expect(docs.writes, isEmpty);
    });

    test('exports write the bytes to the chosen document', () async {
      docs.nextCreate = const DocumentRef(
        uri: 'content://docs/pdf',
        name: 'Song.pdf',
        writable: true,
      );
      expect(
        await dialogs.savePdf([5, 6], suggestedName: 'Song.pdf'),
        'Song.pdf',
      );
      expect(docs.files['content://docs/pdf'], [5, 6]);
      docs.nextCreate = const DocumentRef(
        uri: 'content://docs/gp',
        name: 'Song.gp4',
        writable: true,
      );
      final gp = (await dialogs.pickGuitarProToSave(
        suggestedName: 'Song.gp5',
      ))!;
      expect(gp.endsWith('.gp4'), isTrue);
      await dialogs.writeFile(gp, [8]);
      expect(docs.files['content://docs/gp'], [8]);
    });

    test('imports return the document bytes', () async {
      docs.files['content://docs/mid'] = [0x4d, 0x54];
      docs.nextOpen = const DocumentRef(
        uri: 'content://docs/mid',
        name: 'a.mid',
        writable: false,
      );
      expect(await dialogs.pickMidiToImport(), [0x4d, 0x54]);
    });

    test('two documents with one name get separate working copies', () async {
      docs.files['content://a'] = [1];
      docs.files['content://b'] = [2];
      docs.nextOpen = const DocumentRef(
        uri: 'content://a',
        name: 'S.giproj',
        writable: true,
      );
      final a = (await dialogs.pickProjectToOpen())!;
      docs.nextOpen = const DocumentRef(
        uri: 'content://b',
        name: 'S.giproj',
        writable: true,
      );
      final b = (await dialogs.pickProjectToOpen())!;
      expect(a, isNot(b));
      expect(await File(a).readAsBytes(), [1]);
      expect(await File(b).readAsBytes(), [2]);
    });
  });

  test('safeFileName removes path and reserved characters', () {
    expect(safeFileName('a/b\\c:d*e?.giproj'), 'a_b_c_d_e_.giproj');
    expect(safeFileName('   '), 'Untitled');
    expect(safeFileName('..'), 'Untitled');
    expect(safeFileName('Bài hát.giproj'), 'Bài hát.giproj');
  });

  group('MethodChannelDocuments', () {
    const channel = MethodChannel('test/documents');
    final docs = MethodChannelDocuments(channel);
    final calls = <MethodCall>[];
    void handle(Future<Object?> Function(MethodCall) h) {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (call) {
            calls.add(call);
            return h(call);
          });
    }

    tearDown(() {
      calls.clear();
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null);
    });

    test('open and create pass their arguments and decode the reply', () async {
      handle(
        (call) async => {
          'uri': 'content://x',
          'name': 'S.giproj',
          'writable': true,
          'size': 1234,
        },
      );
      final r = await docs.open(mimeTypes: const ['*/*']);
      expect(r!.uri, 'content://x');
      expect(r.name, 'S.giproj');
      expect(r.writable, isTrue);
      expect(r.size, 1234);
      await docs.create(name: 'N.pdf', mimeType: 'application/pdf');
      expect(calls.map((c) => c.method), ['open', 'create']);
      expect(calls[1].arguments, {
        'name': 'N.pdf',
        'mimeType': 'application/pdf',
      });
    });

    test('a null reply is a cancel', () async {
      handle((call) async => null);
      expect(await docs.open(mimeTypes: const ['*/*']), isNull);
      expect(await docs.create(name: 'a', mimeType: 'b'), isNull);
    });

    test('a reply without a URI is an invalid URI', () async {
      handle((call) async => {'uri': '', 'name': 'x'});
      await expectLater(
        docs.open(mimeTypes: const ['*/*']),
        throwsA(
          isA<FileAccessError>().having((e) => e.code, 'code', 'invalid-uri'),
        ),
      );
    });

    test('platform errors keep their code; unknown codes become io', () async {
      for (final code in [
        'permission-denied',
        'read-only',
        'not-found',
        'busy',
        'interrupted',
        'invalid-uri',
      ]) {
        handle(
          (call) async => throw PlatformException(code: code, message: 'm'),
        );
        await expectLater(
          docs.write('content://x', [1]),
          throwsA(isA<FileAccessError>().having((e) => e.code, 'code', code)),
        );
      }
      handle((call) async => throw PlatformException(code: 'Weird'));
      await expectLater(
        docs.read('content://x'),
        throwsA(isA<FileAccessError>().having((e) => e.code, 'code', 'io')),
      );
    });

    test('read returns the bytes; write sends them', () async {
      handle(
        (call) async =>
            call.method == 'read' ? Uint8List.fromList([3, 4]) : null,
      );
      expect(await docs.read('content://x'), [3, 4]);
      await docs.write('content://x', [5]);
      expect(calls.last.arguments['bytes'], Uint8List.fromList([5]));
    });

    test('no platform side is reported as an error, not a crash', () async {
      // No handler registered: MissingPluginException.
      await expectLater(
        docs.read('content://x'),
        throwsA(isA<FileAccessError>().having((e) => e.code, 'code', 'io')),
      );
    });
  });
}
