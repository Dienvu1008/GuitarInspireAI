import 'dart:io' show Platform;

import 'package:app_platform/app_platform.dart';

import 'package:core_bridge/core_bridge.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'src/android_audio.dart';
import 'src/close_guard.dart';
import 'src/guitar_pro_menu.dart';
import 'src/musicxml_menu.dart';
import 'src/pdf_menu.dart';
import 'src/playback_wiring.dart';
import 'src/soundfont.dart';
import 'src/startup.dart';
import 'src/tools_wiring.dart';

/// Composition root (ADR-004): loads the native core, starts the audio engine, and
/// wires the real services into the feature packages through provider overrides.
Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await CoreBridge.init();

  // Start the shared audio engine. A missing output device is not fatal: the app runs
  // with playback disabled and the transport bar is hidden (ADR-028).
  PlaybackFactory? playback;
  try {
    playback = await CoreBridge.startPlayback(
      soundfontPath: await bundledSoundFontPath(),
    );
  } on ApiError {
    playback = null;
  }

  // ADR-046: on Android, files go through the Storage Access Framework; the
  // file_selector plugin there has no save dialog and opens copies only.
  final saf = Platform.isAndroid
      ? SafFileDialogs(
          channel: const MethodChannelDocuments(),
          workDirectory: applicationCacheDirectory,
        )
      : null;
  runApp(
    ProviderScope(
      overrides: [
        documentFactoryProvider.overrideWithValue(CoreBridge.documents),
        if (saf != null) ...[
          fileDialogsProvider.overrideWithValue(saf),
          projectFileSyncProvider.overrideWithValue(saf),
        ],
        ...playbackOverrides(playback, CoreBridge.midi),
        musicXmlServiceProvider.overrideWithValue(CoreBridge.musicXml),
        pdfServiceProvider.overrideWithValue(CoreBridge.pdf),
        guitarProServiceProvider.overrideWithValue(CoreBridge.guitarPro),
        ...androidAudioOverrides(playbackAvailable: playback != null),
        ...tunerOverrides(
          permission: Platform.isAndroid
              ? const ChannelMicrophonePermission()
              : null,
          clarityFloor: Platform.isAndroid ? androidTunerClarityFloor : null,
        ),
        ...toolsOverrides(),
        ...closeOverrides(),
      ],
      child: const AudioSessionBinding(child: StartupGate()),
    ),
  );
}
