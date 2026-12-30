# ADR-046 Android files through the Storage Access Framework (Phase 7, slice 7-5)

Status: Accepted (autonomous mission authorization, the user's message of 2026-12-30). The user has not reviewed it. Implements the ADR-044 decision C4: Save As through the system create-document dialog; Save overwrites the opened file when the system grants write access.
Date: 2026-12-30
Related documents: [ADR-044](ADR-044-phase-7-android-scope-and-criteria.md), GR-11 (platform code behind adapters), FF-08 (`dart:io` only in `app` and `app_platform`).

## Context

The app opens and saves projects by path: the Rust core reads and writes a `.giproj` zip file (`DocumentFactory.open(path)`, `saveAs(path)`). On desktop the dialogs come from `file_selector`.

On Android, `file_selector_android` (read from its source, `lib/src/file_selector_android.dart`, 2026-12-30) implements `openFile`, `openFiles` and `getDirectoryPath` only:
- `getSaveLocation` is not implemented, so Save As and every export throw `UnimplementedError`.
- `openFile` copies the document into the app cache and returns the copy's path. Save then writes the copy, and the user's file is never changed. The status line would say saved. That is silent data loss.

A Storage Access Framework (SAF) document has a `content://` URI, not a path.

## Decision

1. **A platform channel `guitarinspire/documents`** (`DocumentsBridge.kt`), with four methods:
   - `open(mimeTypes)`: `ACTION_OPEN_DOCUMENT` asking for read, write and persistable grants.
   - `create(name, mimeType)`: `ACTION_CREATE_DOCUMENT`.
   - `read(uri)`.
   - `write(uri, bytes)`: mode `wt`, which truncates first.

   `open` and `create` answer `{uri, name, writable}`, or null on cancel. Grants are made persistable when the provider allows it. `writable` is the app's actual write grant. I/O runs on one background thread.
2. **Error codes**, the same on both sides (Dart `FileAccessError`): `invalid-uri`, `permission-denied`, `read-only`, `not-found`, `io`, `busy` (a picker is already open), `interrupted` (the activity was destroyed before the picker returned). An unknown platform code becomes `io`.
3. **Working copies** (`SafFileDialogs` in `app_platform`).
   - A project opened or created through SAF gets a working copy at `<cache>/documents/<n>/<display name>`. The core opens and saves that path, and the title shows the document's name.
   - After the core saves, `ProjectFileSync.saved(path)` writes the working copy back to the document. Desktop uses `NoProjectFileSync`, which does nothing.
   - The controller turns any `FileAccessError` into a status message. When the write-back fails, the message says "Saved here, but not to your file", and save returns false.
   - A document opened without a write grant is reported as `read-only` on Save. It is never skipped silently.
4. **Imports** read bytes. **Exports** create a document and write the bytes. Guitar Pro export keeps the existing two-step flow: the chosen name selects the version, then `writeFile`.
5. **Failed writes (ADR-044 F2).** SAF has no atomic replace, and mode `wt` truncates before writing. The write-back therefore reads the document first, writes, and reads it back. If the write fails or the read-back differs, it writes the old content again and reports the failure ("The file was left as it was"). If the restore fails too, the message says so and points to Save As. The working copy, saved atomically by the core, always keeps the edit. Added on 2026-12-30, after the first version was found to violate F2 when it was checked against ADR-044.
6. **Size limit (ADR-044 F5).** The channel reports the provider's size. A document above 256 MiB (`maxDocumentBytes`) is refused (`too-large`) before it is read, or after reading when the size is unknown. A corrupted project then fails in the core's validation, with a status message.
7. **No new dependency.** Only platform APIs and the existing Flutter `MethodChannel`.

## Alternatives

- **A pub plugin for SAF** (for example a "shared storage" or "file picker" package): a new dependency to review under ADR-015. None was checked for licence and maintenance in this step. The channel is about 200 lines.
- **Keep `file_selector` and copy back by path**: impossible, because its copy has no link to the source URI.
- **Teach the core to read and write bytes instead of paths**: a larger change to `mc-app` and the FFI, and the recovery and autosave design assumes paths. It may come later. The working copy keeps the core unchanged.

## Consequences

- The core is unchanged (GR-05, GR-11).
- The working copy stays in the cache. The system may delete it when the app is not running. It is re-created from the document on the next open.
- Grants that are not persistable last while the app runs. Reopening after a restart needs the picker again. There is no recent-files list yet.
- If the core saved but the write-back failed, the core reports the document as saved (not dirty), while the user's file is old. The status message says so. A dirty flag set by the adapter would be a domain decision outside the core (GR-05), so it is not done.

## Verification

- Dart contract tests:
  - `packages/app_platform/test/saf_documents_test.dart` (22 tests, including the F2 forced failures: truncation, a corrupt read-back, a failed restore; and F5 oversize): cancel, open copy, wrong file type, save overwrite, save as with a renamed document, read-only, failed read and write, a path the adapter did not hand out, export, import, two documents with one name, file name cleaning, and the channel codec (arguments, null replies, an empty URI, every error code, unknown codes, a missing platform side).
  - `packages/editor_feature/test/file_sync_test.dart` (4 tests): write-back after Save and Save As, a failed write-back, cancel, and picker errors.
- The Kotlin side is built by the CI android job. **It has not run on a device.** The Hardware Validation Backlog row "SAF" lists the run: open, save, Save As, a read-only provider, and a restart.

## Reconsideration conditions

- A device run shows a provider behaviour the codes do not cover.
- The core gains byte-based open and save.
- A recent-files list is added, which needs stored persistable grants.
