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
    private external fun nativeLock()
    private external fun nativeFocused()

    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_SCREEN_OFF) lockVault()
        }
    }

    internal fun lockVault() {
        nativeLock()
        documents.cancel()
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
        }
    }

    override fun onPause() {
        // Only our own, time-limited Android picker may temporarily cover the vault.
        if (!documents.choosing || screenLocked()) lockVault()
        super.onPause()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) nativeFocused()
    }

    override fun onResume() {
        super.onResume()
        if (screenLocked()) lockVault()
    }

    override fun onDestroy() {
        unregisterReceiver(screenOff)
        lockVault()
        super.onDestroy()
    }
}
