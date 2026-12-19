package com.yui100901.secretvault

import android.app.Activity
import android.app.ActivityManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.View
import android.view.autofill.AutofillManager
import android.webkit.WebView

// Android 10+. Some providers open a translucent authentication activity in
// our task. They do not issue an ActivityResult to the app. Observe only the
// framework popup and the lifecycle. Credentials never cross this bridge.
internal class VaultAutofill(
    private val host: Activity,
    private val web: WebView,
    private val lock: () -> Unit,
) {
    private val manager = host.getSystemService(AutofillManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val timeout = Runnable { if (choosing) lock() }
    private var menu: Menu? = null
    private var serial = 0
    private var deadline = 0L
    val choosing get() = deadline != 0L

    private class Menu(val child: Int, val depth: Int, val provider: String) {
        var eligible = false
        var hiddenAt: Long? = null
    }

    private fun task() = runCatching {
        host.getSystemService(ActivityManager::class.java)?.appTasks
            ?.firstNotNullOfOrNull { it.taskInfo?.takeIf { info -> info.taskId == host.taskId } }
    }.getOrNull()

    private fun provider() = runCatching {
        manager?.autofillServiceComponentName?.packageName
    }.getOrNull()

    private val callback = object : AutofillManager.AutofillCallback() {
        override fun onAutofillEvent(view: View, virtualId: Int, event: Int) {
            if (choosing || view !== web) return
            when (event) {
                EVENT_INPUT_SHOWN -> {
                    menu = null
                    val depth = task()?.numActivities ?: return
                    val offer = Menu(virtualId, depth, provider() ?: return)
                    menu = offer
                    web.evaluateJavascript(
                        "document.activeElement?.matches('dialog[open] form[data-new-login] input[data-login]')"
                    ) { result -> offer.eligible = result == "true" }
                }
                EVENT_INPUT_HIDDEN -> {
                    val offer = menu ?: return
                    if (offer.child == virtualId && offer.hiddenAt == null) {
                        offer.hiddenAt = SystemClock.elapsedRealtime()
                    } else menu = null
                }
                else -> menu = null
            }
        }
    }

    // Chromium can replace the callback as the WebView initializes.
    // Reattach before processing the user's tap on the loaded page.
    fun watch() {
        if (!choosing) runCatching { manager?.registerCallback(callback) }
            .onFailure { menu = null }
    }

    fun pause(): Boolean {
        val offer = menu ?: return false
        menu = null
        val hiddenAt = offer.hiddenAt ?: return false
        val now = SystemClock.elapsedRealtime()
        if (!offer.eligible || now - hiddenAt !in 0..1500L || host.isFinishing || host.isChangingConfigurations ||
            host.isInMultiWindowMode || host.isInPictureInPictureMode ||
            offer.provider != provider()) return false
        // Home and app switching don't add an activity to this task.
        // Android can redact the top component of another package.
        val info = task() ?: return false
        val top = info.topActivity?.packageName ?: return false
        if (info.numActivities <= offer.depth || (top.isNotEmpty() && top != offer.provider)) return false

        val request = ++serial
        deadline = now + 90_000L
        main.postDelayed(timeout, 90_000L)
        // Keep the virtual input attached. Making it GONE loses the fill.
        web.alpha = 0f
        web.evaluateJavascript(
            "!document.dispatchEvent(new CustomEvent('vault-fill-start',{cancelable:true,detail:$request}))"
        ) { accepted ->
            if (request == serial && choosing && accepted != "true") lock()
        }
        return true
    }

    fun resume() {
        menu = null
        if (choosing) {
            if (SystemClock.elapsedRealtime() >= deadline) {
                lock()
            } else {
                main.removeCallbacks(timeout)
                deadline = 0L
                web.evaluateJavascript(
                    "document.dispatchEvent(new CustomEvent('vault-fill-return',{detail:$serial}))", null
                )
            }
        }
        web.alpha = 1f
    }

    fun cancel() {
        val pending = choosing
        menu = null
        deadline = 0L
        main.removeCallbacks(timeout)
        if (pending) runCatching { manager?.cancel() }
    }

    fun destroy() {
        cancel()
        runCatching { manager?.unregisterCallback(callback) }
    }
}
