package com.yui100901.secretvault

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.util.Base64
import androidx.activity.result.contract.ActivityResultContracts
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import java.security.KeyStore
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

// This class has no @Command endpoints. Only the native Rust worker holds a
// request ticket. The key and the scanned payload never travel over WebView IPC.
internal class VaultDevice(
    private val host: MainActivity,
    private val reply: (Long, Int, ByteArray?) -> Unit
) {
    private class Request(val ticket: Long, val action: Int, val alias: String, val input: ByteArray) {
        val deadline = SystemClock.elapsedRealtime() + 60_000
        var prompt: BiometricPrompt? = null
        var scanner: VaultScanner? = null
        var cameraGranted = false
        var english = false
        var keyCreated = false // accessed only on the key executor
    }

    private val main = Handler(Looper.getMainLooper())
    // The permission launcher must register during Activity construction.
    // Context services are only available after the base context is attached.
    private val executor by lazy { ContextCompat.getMainExecutor(host) }
    private var active: Request? = null
    private var permissionOwner: Request? = null
    private val timeout = Runnable { active?.let { finish(it, if (it.action == SCAN) EXPIRED else CANCELLED) } }
    private val permission = host.registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val request = permissionOwner ?: return@registerForActivityResult
        permissionOwner = null
        if (active !== request) return@registerForActivityResult
        if (granted) {
            request.cameraGranted = true
            resumed()
        } else {
            finish(request, UNSUPPORTED)
        }
    }

    val busy get() = active != null
    val showingSystemDialog get() = active?.let { it.prompt != null || permissionOwner === it } == true

    private fun foreground() = host.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) &&
        !host.screenLocked() && !host.isFinishing && !host.isDestroyed

    fun status(): Int = runCatching {
        when (BiometricManager.from(host).canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG)) {
            BiometricManager.BIOMETRIC_SUCCESS -> OK
            BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> NOT_ENROLLED
            BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE -> UNSUPPORTED
            else -> UNAVAILABLE
        }
    }.getOrDefault(UNAVAILABLE)

    fun start(ticket: Long, action: Int, id: String, input: ByteArray) {
        if (busy || permissionOwner != null || host.documents.choosing || !foreground()) {
            input.fill(0)
            reply(ticket, LOCKED, null)
            return
        }
        val request = Request(ticket, action, PREFIX + id, input)
        active = request
        main.postDelayed(timeout, 60_000L)
        try {
            host.readEnglishPreference { english ->
                if (!current(request)) return@readEnglishPreference
                if (!foreground()) return@readEnglishPreference finish(request, LOCKED)
                request.english = english
                begin(request, id)
            }
        } catch (_: Exception) {
            finish(request, UNAVAILABLE)
        }
    }

    private fun begin(request: Request, id: String) {
        val action = request.action
        if (action == SCAN) {
            if (ContextCompat.checkSelfPermission(host, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                request.cameraGranted = true
                resumed()
            } else {
                permissionOwner = request
                try {
                    permission.launch(Manifest.permission.CAMERA)
                } catch (_: Exception) {
                    permissionOwner = null
                    finish(request, UNSUPPORTED)
                }
            }
            return
        }
        if (action !in listOf(SEAL, OPEN) || !id.matches(ID)) {
            finish(request, INVALID)
            return
        }
        when (status()) {
            OK -> prepare(request)
            NOT_ENROLLED -> finish(request, KEY_INVALID)
            else -> finish(request, UNSUPPORTED)
        }
    }

    // Permission results can precede RESUMED. Never start capture from the
    // background or allow a late result to authorize another request.
    fun resumed() {
        val request = active ?: return
        if (!foreground() || !request.cameraGranted || request.scanner != null) return
        if (!current(request)) return
        try {
            val scanner = VaultScanner(host, request.english) { state, result -> finish(request, state, result) }
            request.scanner = scanner
            scanner.start()
        } catch (_: Exception) {
            finish(request, UNSUPPORTED)
        }
    }

    fun cancel(ticket: Long? = null) {
        val request = active ?: return
        if (ticket == null || ticket == request.ticket) finish(request, LOCKED)
    }

    fun remove(id: String) {
        if (id.matches(ID)) erase(PREFIX + id)
    }

    private fun current(request: Request): Boolean {
        if (active !== request) return false
        if (host.screenLocked() || SystemClock.elapsedRealtime() >= request.deadline) {
            finish(request, LOCKED)
            return false
        }
        return true
    }

    private fun finish(request: Request, state: Int, result: ByteArray? = null) {
        try {
            if (active !== request) return
            val outcome = if (state == OK && (!foreground() || SystemClock.elapsedRealtime() >= request.deadline)) {
                LOCKED
            } else state
            active = null
            main.removeCallbacks(timeout)
            request.input.fill(0)
            request.scanner?.close()
            if (outcome != OK) {
                runCatching { request.prompt?.cancelAuthentication() }
                if (request.action == SEAL) keys.execute {
                    if (request.keyCreated) runCatching { keyStore().deleteEntry(request.alias) }
                }
            }
            reply(request.ticket, outcome, if (outcome == OK) result else null)
        } finally {
            result?.fill(0)
        }
    }

    // Create a new alias for every enrollment. Never replace an active key
    // before the trial decryption and the Rust-side vault transaction succeed.
    private fun prepare(request: Request) {
        keys.execute {
            val prepared = runCatching {
                val store = keyStore()
                val aes = Cipher.getInstance("AES/GCM/NoPadding")
                if (request.action == SEAL) {
                    check(!store.containsAlias(request.alias))
                    val key = newKey(request.alias)
                    request.keyCreated = true
                    aes.init(Cipher.ENCRYPT_MODE, key)
                } else {
                    val sealed = Base64.decode(request.input, Base64.NO_WRAP)
                    check(sealed.size > IV_LENGTH + 16)
                    val key = store.getKey(request.alias, null) as? SecretKey ?: return@runCatching null
                    aes.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV_LENGTH))
                }
                aes
            }
            main.post {
                if (!current(request)) return@post
                val cipher = prepared.getOrNull()
                if (!foreground()) finish(request, LOCKED)
                else if (cipher == null) {
                    val invalid = prepared.isSuccess || prepared.exceptionOrNull() is KeyPermanentlyInvalidatedException
                    finish(request, if (invalid) KEY_INVALID else UNAVAILABLE)
                } else try {
                    prompt(request, cipher)
                } catch (_: Exception) {
                    finish(request, UNAVAILABLE)
                }
            }
        }
    }

    private fun prompt(request: Request, cipher: Cipher) {
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                val state = when (errorCode) {
                    BiometricPrompt.ERROR_CANCELED, BiometricPrompt.ERROR_USER_CANCELED,
                    BiometricPrompt.ERROR_TIMEOUT, BiometricPrompt.ERROR_NEGATIVE_BUTTON -> CANCELLED
                    // Neither lockout callback indicates a new fingerprint mismatch.
                    BiometricPrompt.ERROR_LOCKOUT -> COOLDOWN
                    BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> CREDENTIAL_REQUIRED
                    BiometricPrompt.ERROR_NO_BIOMETRICS -> KEY_INVALID
                    else -> UNAVAILABLE
                }
                finish(request, state)
            }

            override fun onAuthenticationFailed() {
                // Count each mismatch in Rust, including across process restarts.
                finish(request, MISMATCH)
            }

            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                if (!current(request)) return
                if (!foreground() || result.cryptoObject?.cipher !== cipher) {
                    finish(request, LOCKED)
                    return
                }
                keys.execute {
                    val output = runCatching {
                        cipher.updateAAD(request.alias.toByteArray())
                        if (request.action == SEAL) {
                            check(cipher.iv.size == IV_LENGTH)
                            Base64.encode(cipher.iv + cipher.doFinal(request.input), Base64.NO_WRAP)
                        } else {
                            val sealed = Base64.decode(request.input, Base64.NO_WRAP)
                            cipher.doFinal(sealed, IV_LENGTH, sealed.size - IV_LENGTH)
                        }
                    }.getOrNull()
                    main.post { finish(request, if (output == null) UNAVAILABLE else OK, output) }
                }
            }
        }
        val prompt = BiometricPrompt(host, executor, callback)
        request.prompt = prompt
        val info = BiometricPrompt.PromptInfo.Builder()
            .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            .setTitle("Secret Vault")
            .setSubtitle(if (request.action == SEAL) {
                if (request.english) "Enable biometrics on this device" else "启用本机生物识别"
            } else {
                if (request.english) "Verify your identity" else "验证本机生物识别"
            })
            .setNegativeButtonText(if (request.english) "Cancel" else "取消")
            .build()
        prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
    }

    companion object {
        const val OK = 0
        const val UNSUPPORTED = 1
        const val INVALID = 2
        const val CANCELLED = 3
        private const val LOCKED = 4
        private const val MISMATCH = 5
        private const val KEY_INVALID = 6
        private const val NOT_ENROLLED = 7
        private const val UNAVAILABLE = 8
        private const val EXPIRED = 9
        private const val COOLDOWN = 10
        private const val CREDENTIAL_REQUIRED = 11
        private const val SEAL = 1
        private const val OPEN = 2
        private const val SCAN = 3
        private const val PREFIX = "secret-vault.biometric."
        private const val IV_LENGTH = 12
        private val ID = Regex("[A-Za-z0-9_-]{12,128}")
        private val keys = Executors.newSingleThreadExecutor()

        private fun keyStore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

        private fun erase(alias: String) {
            keys.execute { runCatching { keyStore().deleteEntry(alias) } }
        }

        private fun newKey(alias: String): SecretKey {
            val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setUserAuthenticationRequired(true)
                .setInvalidatedByBiometricEnrollment(true)
            if (Build.VERSION.SDK_INT >= 30) {
                spec.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            } else {
                @Suppress("DEPRECATION")
                spec.setUserAuthenticationValidityDurationSeconds(-1)
            }
            return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
                init(spec.build())
            }.generateKey()
        }
    }
}
