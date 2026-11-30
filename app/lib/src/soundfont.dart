import 'dart:io';

import 'package:flutter/services.dart' show rootBundle;

/// Locates the bundled SoundFont for playback (ADR-026, slice 4c).
///
/// The Windows build copies `GuitarSteel.sf2` next to the executable (see
/// `app/windows/CMakeLists.txt`). At runtime it sits in the same directory as
/// `Platform.resolvedExecutable`, so that is where this looks. If the file is not there
/// (a platform without bundling yet, or a `flutter test` run whose executable is the
/// test host), it returns `null`: the engine then starts with playback disabled and the
/// first Play reports a missing-SoundFont message, with no sine fallback (Q10).
///
/// Only Windows is wired for the MVP (Q-13); other platforms return `null` until their
/// bundling step exists.
Future<String?> bundledSoundFontPath() async {
  // Android (S12): the file is a Flutter asset, copied once to a path the Rust engine can open.
  if (Platform.isAndroid) return _androidSoundFontPath();
  if (!Platform.isWindows) return null;
  final exeDir = File(Platform.resolvedExecutable).parent.path;
  final candidate = '$exeDir${Platform.pathSeparator}$soundFontFileName';
  return File(candidate).existsSync() ? candidate : null;
}

/// File name of the bundled SoundFont, shared with the CMake install rule and tests.
const String soundFontFileName = 'GuitarSteel.sf2';

/// Asset key of the bundled SoundFont on Android (declared in pubspec.yaml).
const String _androidAsset = 'assets/soundfonts/GuitarSteel.sf2';

/// Copies the asset to the app's cache directory once and returns its path. The engine
/// reads a file path, and an asset is not a file. The copy is rewritten when its size
/// differs from the asset (an updated build).
Future<String?> _androidSoundFontPath() async {
  final data = await rootBundle.load(_androidAsset);
  final file = File('${_androidCacheDir()}/$soundFontFileName');
  if (!file.existsSync() || file.lengthSync() != data.lengthInBytes) {
    await file.writeAsBytes(
      data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes),
      flush: true,
    );
  }
  return file.path;
}
/// The app's private cache directory. Directory.systemTemp is / on Android because
/// Flutter sets no TMPDIR. The package name comes from /proc/self/cmdline, so no plugin
/// is needed for the spike. A platform channel or path_provider replaces this in Phase 7.
String _androidCacheDir() {
  final cmdline = File('/proc/self/cmdline').readAsBytesSync();
  final end = cmdline.indexOf(0);
  final name = String.fromCharCodes(end < 0 ? cmdline : cmdline.sublist(0, end));
  return '/data/user/0/$name/cache';
}