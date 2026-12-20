package com.kuwushagra.koai

/**
 * JNI bridge between Kotlin KeystoreCredentialStore and Rust credential module.
 */
object KeystoreCredentialBridge {

    /**
     * Native function in Rust (`credential.rs`) that accepts the JNI environment
     * and saves the JavaVM pointer for subsequent background thread JNI calls.
     */
    external fun initKeystore(context: Any)

    init {
        try {
            System.loadLibrary("koai_lib")
        } catch (_: UnsatisfiedLinkError) {
            // Library will be loaded by Tauri runtime at app startup
        }
    }
}
