package com.kuwushagra.koai

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Secure AI credential storage backed by Android Keystore.
 *
 * Uses AES-256-GCM authenticated encryption with a non-exportable key
 * generated and stored in the Android Keystore system. Only encrypted
 * ciphertext is persisted to app-private SharedPreferences. The encryption
 * key never leaves the Keystore and is never exposed to Rust or JavaScript.
 */
object KeystoreCredentialStore {

    private const val PREFS_NAME = "koai_keystore_credentials"
    private const val KEY_ALIAS = "koai_credential_encryption_key"
    private const val GCM_TAG_BITS = 128

    private lateinit var context: Context

    /** Initialize with the application context. Call from Activity.onCreate. */
    fun init(ctx: Context) {
        context = ctx.applicationContext
    }

    private fun prefs(): SharedPreferences =
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    /**
     * Get or create the AES-256-GCM encryption key in Android Keystore.
     * The key is non-exportable and never exposed outside the Keystore.
     */
    @Throws(GeneralSecurityException::class)
    private fun getOrCreateKey(): SecretKey {
        val keyStore = KeyStore.getInstance("AndroidKeyStore")
        keyStore.load(null)

        if (!keyStore.containsAlias(KEY_ALIAS)) {
            val keyGenerator = KeyGenerator.getInstance(
                KeyProperties.KEY_ALGORITHM_AES,
                "AndroidKeyStore"
            )
            keyGenerator.init(
                KeyGenParameterSpec.Builder(
                    KEY_ALIAS,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
                )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                // Randomized IV: the system generates a random IV per operation.
                // We retrieve it via cipher.getIV() after init/doFinal.
                .setRandomizedEncryptionRequired(true)
                .build()
            )
            keyGenerator.generateKey()
        }

        return keyStore.getKey(KEY_ALIAS, null) as SecretKey
    }

    /**
     * Encrypt and store an API key for the given provider.
     * Returns true on success, false on any Keystore or encryption error.
     * Never stores plaintext; only ciphertext + IV are persisted.
     */
    fun saveCredential(provider: String, apiKey: String): Boolean {
        return try {
            val key = getOrCreateKey()
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key)
            val encrypted = cipher.doFinal(apiKey.toByteArray(Charsets.UTF_8))
            val iv = cipher.getIV() ?: return false

            // Persist IV (prepended) + ciphertext as base64
            val combined = ByteArray(iv.size + encrypted.size)
            System.arraycopy(iv, 0, combined, 0, iv.size)
            System.arraycopy(encrypted, 0, combined, iv.size, encrypted.size)

            prefs().edit()
                .putString(provider, Base64.encodeToString(combined, Base64.DEFAULT))
                .apply()
            true
        } catch (e: GeneralSecurityException) {
            false
        }
    }

    /**
     * Retrieve and decrypt the API key for the given provider.
     * Returns null if no credential exists or decryption fails.
     */
    fun getCredential(provider: String): String? {
        return try {
            val encoded = prefs().getString(provider, null) ?: return null
            val combined = Base64.decode(encoded, Base64.DEFAULT)

            if (combined.size < 12 + 16) return null // IV + min ciphertext + tag

            val iv = combined.copyOfRange(0, 12)
            val ciphertext = combined.copyOfRange(12, combined.size)

            val key = getOrCreateKey()
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(
                Cipher.DECRYPT_MODE,
                key,
                GCMParameterSpec(GCM_TAG_BITS, iv)
            )
            val decrypted = cipher.doFinal(ciphertext)
            String(decrypted, Charsets.UTF_8)
        } catch (e: GeneralSecurityException) {
            // Corrupted ciphertext, invalidated key, or authentication failure
            null
        }
    }

    /** Check whether a credential exists for the given provider. */
    fun hasCredential(provider: String): Boolean {
        return prefs().contains(provider)
    }

    /** Delete the credential for the given provider. */
    fun deleteCredential(provider: String): Boolean {
        return prefs().edit().remove(provider).commit()
    }
}
