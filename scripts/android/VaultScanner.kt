package com.yui100901.secretvault

import android.app.Dialog
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.ViewGroup.LayoutParams
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

// The preview is native and never sent to a website, image file or gallery.
// The single analyzer thread sends only tightly packed luminance to the same
// Rust QR reader used for desktop cameras and screenshot imports.
internal class VaultScanner(
    private val host: MainActivity,
    private val english: Boolean,
    private val finish: (Int, ByteArray?) -> Unit
) {
    private val main = Handler(Looper.getMainLooper())
    private val dialog = Dialog(host, android.R.style.Theme_Material_NoActionBar)
    private val preview = Preview.Builder().build()
    private val analysis = ImageAnalysis.Builder()
        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
        .build()
    private val executor = Executors.newSingleThreadExecutor()
    private var provider: ProcessCameraProvider? = null
    @Volatile private var closed = false

    private external fun nativeReadQr(width: Int, height: Int, pixels: ByteArray): ByteArray?

    fun start() {
        val view = PreviewView(host).apply {
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
            scaleType = PreviewView.ScaleType.FIT_CENTER
        }
        val layout = LinearLayout(host).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setBackgroundColor(Color.BLACK)
            fitsSystemWindows = true
            addView(TextView(host).apply {
                setTextColor(Color.WHITE)
                textSize = 18f
                gravity = Gravity.CENTER
                setPadding(20, 48, 20, 20)
                text = if (english) "Point at one authenticator QR code" else "将一个动态码二维码放入画面"
            })
            addView(view, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f))
            addView(Button(host).apply {
                text = if (english) "Cancel" else "取消"
                setOnClickListener { dialog.cancel() }
            }, LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT).apply {
                bottomMargin = (host.resources.displayMetrics.density * 48).toInt()
            })
        }
        dialog.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        dialog.setContentView(layout)
        dialog.setOnCancelListener { finish(VaultDevice.CANCELLED, null) }
        dialog.show()

        val future = ProcessCameraProvider.getInstance(host)
        future.addListener({
            if (closed) return@addListener
            try {
                val cameras = future.get()
                val selector = if (cameras.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                    CameraSelector.DEFAULT_BACK_CAMERA
                } else CameraSelector.DEFAULT_FRONT_CAMERA
                provider = cameras
                preview.setSurfaceProvider(view.surfaceProvider)
                analysis.setAnalyzer(executor, ::inspect)
                cameras.bindToLifecycle(host, selector, preview, analysis)
            } catch (_: Exception) {
                finish(VaultDevice.UNSUPPORTED, null)
            }
        }, ContextCompat.getMainExecutor(host))
    }

    private fun inspect(image: ImageProxy) {
        try {
            if (closed) return
            val width = image.width
            val height = image.height
            if (width !in 21..1280 || height !in 21..1280) {
                main.post { finish(VaultDevice.UNSUPPORTED, null) }
                return
            }
            val plane = image.planes[0]
            val buffer = plane.buffer.duplicate()
            val origin = buffer.position()
            val pixels = ByteArray(width * height)
            val code = try {
                for (row in 0 until height) {
                    buffer.position(origin + row * plane.rowStride)
                    buffer.get(pixels, row * width, width)
                }
                nativeReadQr(width, height, pixels)
            } finally {
                pixels.fill(0)
            }
            if (code != null) main.post {
                finish(if (code.isEmpty()) VaultDevice.INVALID else VaultDevice.OK, code)
            }
        } catch (_: Exception) {
            main.post { finish(VaultDevice.INVALID, null) }
        } finally {
            image.close()
        }
    }

    fun close() {
        closed = true
        runCatching { analysis.clearAnalyzer() }
        runCatching { provider?.unbind(preview, analysis) }
        executor.shutdown()
        runCatching { dialog.dismiss() }
    }
}
