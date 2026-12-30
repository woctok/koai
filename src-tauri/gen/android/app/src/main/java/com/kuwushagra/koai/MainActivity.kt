package com.kuwushagra.koai

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()

    // Initialize the Android Keystore credential store with the app context.
    KeystoreCredentialStore.init(this)

    // Pass the JNI environment/JavaVM to Rust so it can call
    // KeystoreCredentialStore methods from any thread.
    KeystoreCredentialBridge.initKeystore(this)

    super.onCreate(savedInstanceState)
  }
}
