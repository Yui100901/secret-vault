package com.yui100901.secretvault

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.system.Os
import android.system.OsConstants
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.Lifecycle
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import kotlin.concurrent.thread

@TauriPlugin
class VaultDocumentsPlugin(activity: Activity) : Plugin(activity) {
    @Command
    fun openBrowser(invoke: Invoke) {
        val opened = runCatching {
            val host = invoke.activity as MainActivity
            val uri = Uri.parse(invoke.getArgs().getString("url"))
            check(host.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) && !host.screenLocked())
            check(uri.scheme in listOf("https", "http") && !uri.host.isNullOrBlank() && uri.userInfo == null)
            host.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
        }.isSuccess
        invoke.resolveObject(mapOf("opened" to opened))
    }

    @Command
    fun choose(invoke: Invoke) {
        val host = invoke.activity as? MainActivity
        if (host == null) {
            invoke.result("locked")
            return
        }
        host.documents.start(invoke, invoke.getArgs().optString("extension", "invalid"))
    }
}

private fun Invoke.result(state: String) = resolveObject(mapOf("state" to state))

// Registered during Activity construction. Results belong to this activity only.
internal class DocumentPicker(private val host: MainActivity) {
    private class Request(val invoke: Invoke, val extension: String) {
        val expiresAt = SystemClock.elapsedRealtime() + TIMEOUT_MS
        val cancellation = CancellationSignal()
    }

    private val main = Handler(Looper.getMainLooper())
    private var pending: Request? = null
    private val timeout = Runnable { if (pending != null) host.lockVault() }
    var choosing = false
        private set

    private val launcher = host.registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        choosing = false
        val request = pending ?: return@registerForActivityResult
        val uri = result.data?.data
        when {
            expired(request) -> host.lockVault()
            result.resultCode == Activity.RESULT_CANCELED -> finish(request, "cancelled")
            result.resultCode != Activity.RESULT_OK || uri == null || uri.scheme != ContentResolver.SCHEME_CONTENT ->
                finish(request, "invalid")
            else -> open(request, uri)
        }
    }

    fun start(invoke: Invoke, extension: String) {
        if (pending != null || choosing || host.device.busy || !host.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) ||
            host.screenLocked()
        ) {
            invoke.result("locked")
            return
        }
        val mime = when (extension) {
            "" -> "*/*"
            "qr" -> "image/*"
            "pvault", "svault" -> "application/octet-stream"
            "csv" -> "text/csv"
            "json" -> "application/json"
            else -> {
                invoke.result("invalid")
                return
            }
        }
        val reading = extension.isEmpty() || extension == "qr"
        val action = if (reading) Intent.ACTION_OPEN_DOCUMENT else Intent.ACTION_CREATE_DOCUMENT
        val intent = Intent(action).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = mime
            putExtra(Intent.EXTRA_LOCAL_ONLY, true)
            if (extension == "qr") putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/png", "image/jpeg"))
            if (!reading) putExtra(Intent.EXTRA_TITLE, "secret-vault.$extension")
        }
        val request = Request(invoke, extension)
        pending = request
        choosing = true
        main.postDelayed(timeout, TIMEOUT_MS)
        try {
            launcher.launch(intent)
        } catch (_: Exception) {
            choosing = false
            finish(request, "failed")
        }
    }

    fun cancel() {
        val request = pending ?: return
        finish(request, "locked")
        // A cancellation may synchronously enter the provider over Binder.
        if (!choosing) thread(name = "vault-cancel", isDaemon = true) {
            runCatching { request.cancellation.cancel() }
        }
    }

    private fun expired(request: Request): Boolean =
        host.screenLocked() || SystemClock.elapsedRealtime() >= request.expiresAt

    private fun finish(request: Request, state: String) {
        pending = null
        main.removeCallbacks(timeout)
        request.invoke.result(state)
    }

    private fun open(request: Request, uri: Uri) {
        // Providers may block. No database lock or Android main thread is held.
        thread(name = "vault-document", isDaemon = true) {
            val descriptor = try {
                openDescriptor(uri, request)
            } catch (_: Exception) {
                null
            }
            main.post {
                if (pending !== request || expired(request)) {
                    runCatching { descriptor?.close() }
                    if (pending === request) host.lockVault()
                } else if (descriptor == null) {
                    finish(request, "failed")
                } else {
                    pending = null
                    main.removeCallbacks(timeout)
                    // Rust owns the descriptor from this point on, including on revocation.
                    request.invoke.resolveObject(mapOf("state" to "open", "fd" to descriptor.detachFd()))
                }
            }
        }
    }

    private fun openDescriptor(uri: Uri, request: Request): ParcelFileDescriptor? {
        if (!DocumentsContract.isDocumentUri(host, uri)) return null
        val resolver = host.contentResolver
        val signal = request.cancellation
        val extension = request.extension
        if (extension.isEmpty() || extension == "qr") {
            val pfd = resolver.openFileDescriptor(uri, "r", signal) ?: return null
            try {
                // A provider pipe must not trap the command worker after the vault locks.
                if (pfd.statSize < 0) {
                    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
                        pfd.close()
                        return null
                    }
                    val flags = Os.fcntlInt(pfd.fileDescriptor, OsConstants.F_GETFL, 0)
                    Os.fcntlInt(pfd.fileDescriptor, OsConstants.F_SETFL, flags or OsConstants.O_NONBLOCK)
                }
                return pfd
            } catch (e: Exception) {
                pfd.close()
                throw e
            }
        }
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null, signal)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }
        if (name?.endsWith(".$extension", ignoreCase = true) != true) return null
        // "rw" does not request truncation. Rust rejects non-empty and non-regular files.
        return resolver.openFileDescriptor(uri, "rw", signal)
    }

    private companion object {
        const val TIMEOUT_MS = 90_000L
    }
}
