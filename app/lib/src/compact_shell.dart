import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:playback_feature/playback_feature.dart';
import 'package:tools_feature/tools_feature.dart';

import 'playback_wiring.dart';

/// Screens narrower than this use the compact layout (ADR-044 U1).
const double compactWidth = 600;

/// Screens shorter than this (a phone in landscape) also use the compact layout.
const double compactHeight = 500;

/// True when [size] needs the compact, touch-first layout.
bool isCompact(Size size) =>
    size.width < compactWidth || size.height < compactHeight;

enum _Tab { tuner, chords, score }

/// Phone layout: bottom navigation (a rail in landscape) with the Tuner, Chords and
/// Score screens. Every action goes through the same providers and the same key
/// handler as the desktop shell, so the core still owns every rule (GR-05).
class CompactBody extends ConsumerStatefulWidget {
  const CompactBody({super.key, required this.keys});
  final KeyboardHandler keys;

  @override
  ConsumerState<CompactBody> createState() => _CompactBodyState();
}

class _CompactBodyState extends ConsumerState<CompactBody> {
  _Tab _tab = _Tab.score;

  void _select(int i) {
    final tab = _Tab.values[i];
    if (tab == _tab) return;
    setState(() => _tab = tab);
    // The microphone is live only while the Tuner screen is shown (privacy).
    ref.read(tunerVisibleProvider.notifier).set(tab == _Tab.tuner);
  }

  @override
  Widget build(BuildContext context) {
    final size = MediaQuery.sizeOf(context);
    final landscape = size.width > size.height;
    const destinations = [
      (Icons.graphic_eq, 'Tuner'),
      (Icons.music_note, 'Chords'),
      (Icons.queue_music, 'Score'),
    ];
    final page = switch (_tab) {
      _Tab.tuner => const TunerView(),
      _Tab.chords => const ChordFinderView(),
      _Tab.score => _ScorePage(keys: widget.keys, landscape: landscape),
    };
    final content = Column(
      children: [
        _Header(onTracks: _tab == _Tab.score),
        const Divider(height: 1),
        Expanded(child: page),
      ],
    );
    if (landscape) {
      return Row(
        children: [
          NavigationRail(
            selectedIndex: _tab.index,
            onDestinationSelected: _select,
            labelType: NavigationRailLabelType.all,
            minWidth: 72,
            destinations: [
              for (final d in destinations)
                NavigationRailDestination(icon: Icon(d.$1), label: Text(d.$2)),
            ],
          ),
          const VerticalDivider(width: 1),
          Expanded(child: content),
        ],
      );
    }
    return Column(
      children: [
        Expanded(child: content),
        NavigationBar(
          selectedIndex: _tab.index,
          onDestinationSelected: _select,
          destinations: [
            for (final d in destinations)
              NavigationDestination(icon: Icon(d.$1), label: d.$2),
          ],
        ),
      ],
    );
  }
}

class _Header extends ConsumerWidget {
  const _Header({required this.onTracks});
  final bool onTracks;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.watch(editorProvider);
    final editor = ref.read(editorProvider.notifier);
    return SizedBox(
      height: 48,
      child: Row(
        children: [
          IconButton(
            key: const ValueKey('compact-tracks'),
            tooltip: 'Tracks',
            icon: const Icon(Icons.library_music_outlined),
            onPressed: onTracks
                ? () => Scaffold.of(context).openDrawer()
                : null,
          ),
          Expanded(
            child: Text(
              s.title,
              key: const ValueKey('document-title'),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          PopupMenuButton<VoidCallback>(
            key: const ValueKey('compact-file-menu'),
            tooltip: 'File',
            onSelected: (run) => run(),
            itemBuilder: (_) => [
              PopupMenuItem(
                value: editor.newDocument,
                child: const Text('New'),
              ),
              PopupMenuItem(value: editor.open, child: const Text('Open...')),
              PopupMenuItem(value: editor.save, child: const Text('Save')),
              PopupMenuItem(
                value: editor.saveAs,
                child: const Text('Save As...'),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _ScorePage extends ConsumerWidget {
  const _ScorePage({required this.keys, required this.landscape});
  final KeyboardHandler keys;
  final bool landscape;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.watch(editorProvider);
    final transport = ref.watch(playbackAvailableProvider)
        ? TransportBar(cursorMasterBar: s.cursor.bar)
        : null;
    final tab = const TabView();
    if (landscape) {
      return Row(
        children: [
          Expanded(
            child: Column(
              children: [
                if (transport != null) ...[
                  SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: transport,
                  ),
                  const Divider(height: 1),
                ],
                Expanded(child: tab),
              ],
            ),
          ),
          const VerticalDivider(width: 1),
          SizedBox(width: 248, child: EditPad(keys: keys)),
        ],
      );
    }
    return Column(
      children: [
        if (transport != null) ...[
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: transport,
          ),
          const Divider(height: 1),
        ],
        Expanded(child: tab),
        const Divider(height: 1),
        SizedBox(height: 240, child: EditPad(keys: keys)),
      ],
    );
  }
}
