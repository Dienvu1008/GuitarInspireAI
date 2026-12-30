import 'dart:io';

import 'package:flutter/services.dart';

import 'file_dialogs.dart';

/// A file the user chose through the Android Storage Access Framework (ADR-046).
final class DocumentRef {
  const DocumentRef({
    required this.uri,
    required this.name,
    required this.writable,
  });

  /// The `content://` URI. Opaque: only the channel reads or writes it.
  final String uri;

  /// The display name the provider reports, for example `Song.giproj`.
  final String name;

  /// The app holds write permission for [uri] (persisted when the provider allows).
  final bool writable;
}

/// Why a file could not be opened, read or written. Shown to the user as a status
/// message; never a crash (ADR-046).
final class FileAccessError implements Exception {
  const FileAccessError(this.code, this.message);

  /// One of [FileAccessError.codes].
  final String code;
  final String message;

  /// Codes the channel reports. Anything else from the platform becomes `io`.
  static const codes = {
    'invalid-uri', // the URI is malformed or its provider is gone
    'permission-denied', // no read or write grant (or it was revoked)
    'read-only', // the provider refuses writes to this document
    'not-found', // the document was deleted
    'io', // a read or write failed
    'busy', // another picker is already open
    'interrupted', // the activity went away before the picker returned
  };

  @override
  String toString() => 'FileAccessError($code): $message';
}

/// The Storage Access Framework operations the app needs. The Kotlin side is
/// `DocumentsBridge.kt`; tests use a fake or a mocked [MethodChannel].
abstract interface class DocumentChannel {
  /// `ACTION_OPEN_DOCUMENT`. `null` when the user cancels.
  Future<DocumentRef?> open({required List<String> mimeTypes});

  /// `ACTION_CREATE_DOCUMENT` with a suggested [name]. The provider may change the name
  /// (for example to avoid a clash); `null` when the user cancels.
  Future<DocumentRef?> create({required String name, required String mimeType});

  Future<Uint8List> read(String uri);

  /// Replaces the document's content (mode `wt`: truncate, then write).
  Future<void> write(String uri, List<int> bytes);
}

/// [DocumentChannel] over the `guitarinspire/documents` method channel.
final class MethodChannelDocuments implements DocumentChannel {
  const MethodChannelDocuments([
    this._channel = const MethodChannel('guitarinspire/documents'),
  ]);

  final MethodChannel _channel;

  @override
  Future<DocumentRef?> open({required List<String> mimeTypes}) =>
      _ref('open', {'mimeTypes': mimeTypes});

  @override
  Future<DocumentRef?> create({
    required String name,
    required String mimeType,
  }) => _ref('create', {'name': name, 'mimeType': mimeType});

  @override
  Future<Uint8List> read(String uri) async {
    final bytes = await _call<Uint8List>('read', {'uri': uri});
    if (bytes == null) {
      throw const FileAccessError('io', 'The file could not be read.');
    }
    return bytes;
  }

  @override
  Future<void> write(String uri, List<int> bytes) =>
      _call<void>('write', {'uri': uri, 'bytes': Uint8List.fromList(bytes)});

  Future<DocumentRef?> _ref(String method, Map<String, Object?> args) async {
    final map = await _call<Map<Object?, Object?>>(method, args);
    if (map == null) return null;
    final uri = map['uri'];
    final name = map['name'];
    if (uri is! String || uri.isEmpty) {
      throw const FileAccessError(
        'invalid-uri',
        'The file picker returned no file.',
      );
    }
    return DocumentRef(
      uri: uri,
      name: name is String && name.isNotEmpty ? name : 'Untitled',
      writable: map['writable'] == true,
    );
  }

  Future<T?> _call<T>(String method, Map<String, Object?> args) async {
    try {
      return await _channel.invokeMethod<T>(method, args);
    } on PlatformException catch (e) {
      final code = FileAccessError.codes.contains(e.code) ? e.code : 'io';
      throw FileAccessError(code, e.message ?? e.code);
    } on MissingPluginException {
      throw const FileAccessError(
        'io',
        'File access is not available on this device.',
      );
    }
  }
}

/// Called after the core saved a project to [path], so a platform that keeps a
/// working copy can write it back to the user's file (ADR-046). Desktop does nothing.
abstract interface class ProjectFileSync {
  Future<void> saved(String path);
}

final class NoProjectFileSync implements ProjectFileSync {
  const NoProjectFileSync();

  @override
  Future<void> saved(String path) async {}
}

/// Android file dialogs (ADR-046). The core opens and saves projects by path, and a
/// SAF document has no path, so each project gets a working copy in the app cache,
/// named like the document so the title shows its name. Saving writes the working
/// copy and then [saved] writes it back to the document. Imports read bytes;
/// exports create a document and write bytes. Errors are [FileAccessError]s.
final class SafFileDialogs implements FileDialogs, ProjectFileSync {
  SafFileDialogs({required this.channel, required this.workDirectory});

  final DocumentChannel channel;

  /// The folder for working copies (the app's cache folder).
  final Future<String> Function() workDirectory;

  /// Working copy path → the document it belongs to.
  final Map<String, DocumentRef> _origins = {};
  int _next = 0;

  /// The document behind a working copy, if any (for tests and the title).
  DocumentRef? originOf(String path) => _origins[path];

  static const _projectMime = 'application/octet-stream';

  @override
  Future<String?> pickProjectToOpen() async {
    final ref = await channel.open(mimeTypes: const ['*/*']);
    if (ref == null) return null;
    if (!ref.name.toLowerCase().endsWith('.$projectExtension')) {
      throw FileAccessError(
        'invalid-uri',
        '"${ref.name}" is not a GuitarInspire project (.$projectExtension).',
      );
    }
    final bytes = await channel.read(ref.uri);
    final path = await _workingPath(ref.name);
    await File(path).writeAsBytes(bytes, flush: true);
    _origins[path] = ref;
    return path;
  }

  @override
  Future<String?> pickProjectToSave({required String suggestedName}) async {
    final ref = await channel.create(
      name: suggestedName,
      mimeType: _projectMime,
    );
    if (ref == null) return null;
    final path = await _workingPath(ref.name);
    _origins[path] = ref;
    return path;
  }

  @override
  Future<void> saved(String path) async {
    final ref = _origins[path];
    if (ref == null) return;
    if (!ref.writable) {
      throw FileAccessError(
        'read-only',
        '"${ref.name}" cannot be written. Use Save As to keep your changes.',
      );
    }
    await channel.write(ref.uri, await File(path).readAsBytes());
  }

  @override
  Future<List<int>?> pickMidiToImport() => _import();

  @override
  Future<List<int>?> pickGuitarProToImport() => _import();

  @override
  Future<String?> saveMidi(List<int> bytes, {required String suggestedName}) =>
      _export(bytes, suggestedName, 'audio/midi');

  @override
  Future<String?> saveMusicXml(
    List<int> bytes, {
    required String suggestedName,
  }) => _export(bytes, suggestedName, 'application/vnd.recordare.musicxml+xml');

  @override
  Future<String?> savePdf(List<int> bytes, {required String suggestedName}) =>
      _export(bytes, suggestedName, 'application/pdf');

  @override
  Future<String?> pickGuitarProToSave({required String suggestedName}) async {
    final ref = await channel.create(
      name: suggestedName,
      mimeType: 'application/octet-stream',
    );
    if (ref == null) return null;
    // The name selects the version (ADR-036); the bytes come later via writeFile.
    final path = await _workingPath(ref.name);
    _origins[path] = ref;
    return path;
  }

  @override
  Future<void> writeFile(String path, List<int> bytes) async {
    final ref = _origins[path];
    if (ref == null) {
      await File(path).writeAsBytes(bytes, flush: true);
      return;
    }
    await channel.write(ref.uri, bytes);
  }

  Future<List<int>?> _import() async {
    final ref = await channel.open(mimeTypes: const ['*/*']);
    if (ref == null) return null;
    return channel.read(ref.uri);
  }

  Future<String?> _export(List<int> bytes, String name, String mime) async {
    final ref = await channel.create(name: name, mimeType: mime);
    if (ref == null) return null;
    await channel.write(ref.uri, bytes);
    return ref.name;
  }

  /// A fresh folder per working copy, so two documents with one name do not clash.
  Future<String> _workingPath(String name) async {
    final base = await workDirectory();
    final dir = Directory(
      '$base${Platform.pathSeparator}documents${Platform.pathSeparator}${_next++}',
    );
    await dir.create(recursive: true);
    return '${dir.path}${Platform.pathSeparator}${safeFileName(name)}';
  }
}

/// [name] with the characters no file system accepts replaced by `_`, and never empty.
String safeFileName(String name) {
  final cleaned = name.replaceAll(RegExp(r'[\\/:*?"<>|\x00-\x1F]'), '_').trim();
  return cleaned.isEmpty || cleaned == '.' || cleaned == '..'
      ? 'Untitled'
      : cleaned;
}
