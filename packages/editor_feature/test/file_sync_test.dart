// ADR-046: the controller writes a saved project back through ProjectFileSync and
// turns file access errors into status messages.
import 'package:app_platform/app_platform.dart';
import 'package:core_bridge/testing.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

final class _Dialogs implements FileDialogs {
  String? savePath = 'work/Song.giproj';
  FileAccessError? openError;
  FileAccessError? saveError;

  @override
  Future<String?> pickProjectToOpen() async {
    if (openError != null) throw openError!;
    return null;
  }

  @override
  Future<String?> pickProjectToSave({required String suggestedName}) async {
    if (saveError != null) throw saveError!;
    return savePath;
  }

  @override
  Future<List<int>?> pickMidiToImport() async => null;
  @override
  Future<String?> saveMusicXml(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<String?> saveMidi(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<String?> savePdf(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<List<int>?> pickGuitarProToImport() async => null;
  @override
  Future<String?> pickGuitarProToSave({required String suggestedName}) async =>
      null;
  @override
  Future<void> writeFile(String path, List<int> bytes) async {}
}

final class _Sync implements ProjectFileSync {
  final List<String> synced = [];
  FileAccessError? error;

  @override
  Future<void> saved(String path) async {
    if (error != null) throw error!;
    synced.add(path);
  }
}

void main() {
  late _Dialogs dialogs;
  late _Sync sync;
  late ProviderContainer c;

  setUp(() {
    dialogs = _Dialogs();
    sync = _Sync();
    c = ProviderContainer(
      overrides: [
        documentFactoryProvider.overrideWithValue(FakeDocumentFactory()),
        fileDialogsProvider.overrideWithValue(dialogs),
        projectFileSyncProvider.overrideWithValue(sync),
      ],
    );
    addTearDown(c.dispose);
  });

  DocumentController editor() => c.read(editorProvider.notifier);

  test('save as and save write back the location the core saved to', () async {
    expect(await editor().saveAs(), isTrue);
    final location = c.read(editorProvider).summary.location;
    expect(location, isNotNull);
    expect(sync.synced, [location]);
    expect(await editor().save(), isTrue);
    expect(sync.synced, [location, location]);
  });

  test('a failed write-back is reported and save returns false', () async {
    sync.error = const FileAccessError('read-only', 'cannot be written');
    expect(await editor().saveAs(), isFalse);
    expect(
      c.read(editorProvider).message,
      'Saved here, but not to your file: cannot be written',
    );
  });

  test('a cancelled save as does not save or sync', () async {
    dialogs.savePath = null;
    expect(await editor().saveAs(), isFalse);
    expect(sync.synced, isEmpty);
    expect(c.read(editorProvider).summary.location, isNull);
  });

  test('picker errors become messages, not crashes', () async {
    dialogs.openError = const FileAccessError('busy', 'a picker is open');
    expect(await editor().open(), isFalse);
    expect(
      c.read(editorProvider).message,
      'Could not open the file: a picker is open',
    );
    dialogs.saveError = const FileAccessError(
      'interrupted',
      'the app was closed',
    );
    expect(await editor().saveAs(), isFalse);
    expect(
      c.read(editorProvider).message,
      'Could not save: the app was closed',
    );
    expect(sync.synced, isEmpty);
  });
}
