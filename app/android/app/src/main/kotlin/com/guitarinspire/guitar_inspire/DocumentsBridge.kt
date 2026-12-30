package com.guitarinspire.guitar_inspire

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.provider.OpenableColumns
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.FileNotFoundException
import java.io.IOException
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The Storage Access Framework for the `guitarinspire/documents` channel (ADR-046).
 *
 * - `open` and `create` start the system picker and answer `{uri, name, writable}`, or
 *   null when the user cancels. Read and write grants are made persistable when the
 *   provider offers them.
 * - `read` and `write` run on one background thread and answer on the main thread.
 *   `write` truncates first (mode "wt").
 * - Errors use the codes of the Dart `FileAccessError`: invalid-uri, permission-denied,
 *   read-only, not-found, io, busy, interrupted.
 *
 * Contract tests are on the Dart side. This class has no device test yet (Hardware
 * Validation Backlog, SAF).
 */
class DocumentsBridge(private val activity: Activity) {
    private var pending: MethodChannel.Result? = null
    private val io: ExecutorService = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "open" -> {
                val types = call.argument<List<String>>("mimeTypes").orEmpty()
                pick(result, REQUEST_OPEN) {
                    Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                        addCategory(Intent.CATEGORY_OPENABLE)
                        type = "*/*"
                        if (types.isNotEmpty() && types != listOf("*/*")) {
                            putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
                        }
                        addFlags(
                            Intent.FLAG_GRANT_READ_URI_PERMISSION or
                                Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
                        )
                    }
                }
            }
            "create" -> {
                val name = call.argument<String>("name") ?: "Untitled"
                val mime = call.argument<String>("mimeType") ?: "application/octet-stream"
                pick(result, REQUEST_CREATE) {
                    Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                        addCategory(Intent.CATEGORY_OPENABLE)
                        type = mime
                        putExtra(Intent.EXTRA_TITLE, name)
                    }
                }
            }
            "read" -> background(call, result) { uri ->
                activity.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                    ?: throw FileNotFoundException("the provider returned no stream")
            }
            "write" -> {
                val bytes = call.argument<ByteArray>("bytes")
                if (bytes == null) {
                    result.error("io", "no bytes to write", null)
                    return
                }
                background(call, result) { uri ->
                    val out = activity.contentResolver.openOutputStream(uri, "wt")
                        ?: throw FileNotFoundException("the provider returned no stream")
                    out.use { it.write(bytes) }
                    null
                }
            }
            else -> result.notImplemented()
        }
    }

    /** True when the request was one of ours. */
    fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode != REQUEST_OPEN && requestCode != REQUEST_CREATE) return false
        val result = pending ?: return true
        pending = null
        val uri = data?.data
        if (resultCode != Activity.RESULT_OK || uri == null) {
            result.success(null)
            return true
        }
        val flags = data.flags and
            (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        try {
            activity.contentResolver.takePersistableUriPermission(uri, flags)
        } catch (e: SecurityException) {
            // Not persistable: the grant lasts while the app runs, which is enough to
            // open and save now. A later session must pick the file again.
        }
        val writable = activity.checkUriPermission(
            uri,
            Process.myPid(),
            Process.myUid(),
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        ) == PackageManager.PERMISSION_GRANTED
        result.success(
            mapOf(
                "uri" to uri.toString(),
                "name" to displayName(uri),
                "writable" to writable,
                // ADR-044 F5: Dart refuses an oversized document before reading it.
                "size" to size(uri),
            ),
        )
        return true
    }

    /** The provider's reported size in bytes, or null when it does not say. */
    private fun size(uri: Uri): Long? =
        try {
            activity.contentResolver
                .query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)
                ?.use { c -> if (c.moveToFirst() && !c.isNull(0)) c.getLong(0) else null }
        } catch (e: RuntimeException) {
            null
        }

    /** The activity is going away with a picker open: the call cannot complete. */
    fun onDestroy() {
        pending?.error("interrupted", "the app closed before the file was chosen", null)
        pending = null
    }

    private fun pick(result: MethodChannel.Result, request: Int, intent: () -> Intent) {
        if (pending != null) {
            result.error("busy", "another file picker is open", null)
            return
        }
        try {
            pending = result
            activity.startActivityForResult(intent(), request)
        } catch (e: ActivityNotFoundException) {
            pending = null
            result.error("io", "no file picker on this device", null)
        }
    }

    private fun background(
        call: MethodCall,
        result: MethodChannel.Result,
        work: (Uri) -> Any?,
    ) {
        val text = call.argument<String>("uri")
        val uri = text?.let { runCatching { Uri.parse(it) }.getOrNull() }
        if (uri == null || uri.scheme != "content") {
            result.error("invalid-uri", "not a document URI: $text", null)
            return
        }
        io.execute {
            val outcome: Pair<String, String>? = try {
                val value = work(uri)
                main.post { result.success(value) }
                null
            } catch (e: SecurityException) {
                "permission-denied" to (e.message ?: "no permission")
            } catch (e: UnsupportedOperationException) {
                "read-only" to (e.message ?: "the provider does not allow writing")
            } catch (e: FileNotFoundException) {
                "not-found" to (e.message ?: "the file is gone")
            } catch (e: IllegalArgumentException) {
                "invalid-uri" to (e.message ?: "unknown document")
            } catch (e: IOException) {
                "io" to (e.message ?: "read or write failed")
            }
            if (outcome != null) main.post { result.error(outcome.first, outcome.second, null) }
        }
    }

    private fun displayName(uri: Uri): String =
        try {
            activity.contentResolver
                .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        } catch (e: RuntimeException) {
            null
        } ?: uri.lastPathSegment ?: "Untitled"

    private companion object {
        const val REQUEST_OPEN = 4301
        const val REQUEST_CREATE = 4302
    }
}
