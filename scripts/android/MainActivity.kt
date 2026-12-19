package com.yui100901.secretvault

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle

class MainActivity : TauriActivity() {
    internal val documents = DocumentPicker(this)
    internal val device = VaultDevice(this, ::nativeDeviceResult)
    private var vaultView: WebView? = null
    private var autofill: VaultAutofill? = null
    private var pausedForSystemDialog = false
    private external fun nativeLock()
    private external fun nativeBackground(paused: Boolean)
    private external fun nativeFocused()
    private external fun nativeDeviceResult(ticket: Long, status: Int, output: ByteArray?)

    // Called directly by Rust on the activity thread. No Javascript interface.
    private fun vaultDeviceStatus() = device.status()
    private fun vaultDeviceStart(ticket: Long, action: Int, id: String, input: ByteArray) =
        device.start(ticket, action, id, input)
    private fun vaultDeviceCancel(ticket: Long) = device.cancel(ticket)
    private fun vaultDeviceRemove(id: String) = device.remove(id)

    // Match the live in-app selection, including when local storage is disabled.
    // Never use arbitrary text from the WebView in an authentication prompt.
    internal fun readEnglishPreference(done: (Boolean) -> Unit) {
        val view = vaultView ?: return done(false)
        view.evaluateJavascript("document.documentElement.lang === 'en'") { done(it == "true") }
    }

    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_SCREEN_OFF) lockVault()
        }
    }

    internal fun lockVault() {
        nativeLock()
        autofill?.cancel()
        documents.cancel()
        device.cancel()
    }

    internal fun screenLocked(): Boolean =
        (getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager).isKeyguardLocked

    override fun onCreate(savedInstanceState: Bundle?) {
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false)
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        ContextCompat.registerReceiver(
            this, screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF),
            ContextCompat.RECEIVER_NOT_EXPORTED
        )
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        vaultView = webView
        // A dialog can be open before a vault exists. Let the visible UI consume
        // Back first, without waiting for or inferring UI state from a vault lock.
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                webView.evaluateJavascript(
                    "document.dispatchEvent(new Event('vault-back', {bubbles:true, cancelable:true}))"
                ) { unhandled ->
                    if (unhandled != "false" && lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
                        moveTaskToBack(true)
                    }
                }
            }
        })
        if (Build.VERSION.SDK_INT >= 26) {
            webView.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        }
        if (Build.VERSION.SDK_INT >= 29) {
            webView.importantForContentCapture = View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
            autofill = VaultAutofill(this, webView, ::lockVault)
        }
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        autofill?.watch()
    }

    override fun onPause() {
        // A matched system picker has its own deadline and must be
        // cancelled if the activity actually stops. Ordinary app switching
        // uses the vault's background policy.
        pausedForSystemDialog = device.showingSystemDialog
        if (screenLocked()) lockVault()
        else if (!documents.choosing && !pausedForSystemDialog) {
            if (device.busy) lockVault()
            else if (autofill?.pause() != true) nativeBackground(true)
        }
        super.onPause()
    }

    override fun onStop() {
        if (pausedForSystemDialog || device.busy || autofill?.choosing == true) lockVault()
        super.onStop()
    }

    override fun onPostResume() {
        super.onPostResume()
        autofill?.watch()
        window.decorView.post { device.resumed() }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) nativeFocused()
    }

    override fun onResume() {
        if (screenLocked()) lockVault() else nativeBackground(false)
        super.onResume()
        pausedForSystemDialog = false
        autofill?.resume()
    }

    override fun onDestroy() {
        autofill?.destroy()
        autofill = null
        vaultView = null
        unregisterReceiver(screenOff)
        lockVault()
        super.onDestroy()
    }
}
