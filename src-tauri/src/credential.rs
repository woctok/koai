//! Secure cross-platform AI credential storage.
//!
//! Desktop (Windows / macOS / Linux) uses the [`keyring`] crate backed by:
//! - Windows Credential Manager
//! - macOS Keychain
//! - Linux Secret Service API (DBus)
//!
//! Android uses the Android Keystore system with AES-256-GCM authenticated
//! encryption. Encryption keys are non-exportable and never leave the Keystore.
//! Only encrypted ciphertext is persisted to app-private SharedPreferences.
//!
//! Android does not silently fall back to plaintext storage if Keystore is
//! unavailable.

#[cfg(not(target_os = "android"))]
const CREDENTIAL_SERVICE: &str = "koai";

#[cfg(not(target_os = "android"))]
fn entry_for_provider(provider: &str) -> keyring::Entry {
    keyring::Entry::new(CREDENTIAL_SERVICE, provider)
}

/// Saves an API key for a provider into the OS credential store.
#[tauri::command]
pub fn save_ai_credential(provider: String, api_key: String) -> Result<(), String> {
    let provider = provider.trim().to_lowercase();

    if provider.is_empty() {
        return Err("AI provider is required.".into());
    }

    if api_key.trim().is_empty() {
        return Err("API key cannot be empty.".into());
    }

    #[cfg(not(target_os = "android"))]
    {
        let entry = entry_for_provider(&provider);
        entry
            .set_password(api_key.trim())
            .map_err(|e| format!("Failed to save AI credential for {provider}: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "android")]
    {
        crate::credential::android_keystore::save_credential(&provider, api_key.trim())
    }
}

/// Checks whether a credential exists for the given provider.
#[tauri::command]
pub fn has_ai_credential(provider: String) -> Result<bool, String> {
    let provider = provider.trim().to_lowercase();

    if provider.is_empty() {
        return Err("AI provider is required.".into());
    }

    #[cfg(not(target_os = "android"))]
    {
        let entry = entry_for_provider(&provider);
        match entry.get_password() {
            Ok(_) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(format!("Failed to check AI credential for {provider}: {e}")),
        }
    }

    #[cfg(target_os = "android")]
    {
        crate::credential::android_keystore::has_credential(&provider)
    }
}

/// Deletes the credential for the given provider.
#[tauri::command]
pub fn delete_ai_credential(provider: String) -> Result<(), String> {
    let provider = provider.trim().to_lowercase();

    if provider.is_empty() {
        return Err("AI provider is required.".into());
    }

    #[cfg(not(target_os = "android"))]
    {
        let entry = entry_for_provider(&provider);
        match entry.delete_password() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!(
                "Failed to delete AI credential for {provider}: {e}"
            )),
        }
    }

    #[cfg(target_os = "android")]
    {
        crate::credential::android_keystore::delete_credential(&provider)
    }
}

/// Retrieves the stored API key for a provider from the OS credential store.
pub fn get_ai_credential(provider: &str) -> Result<Option<String>, String> {
    let provider = provider.trim().to_lowercase();

    if provider.is_empty() {
        return Ok(None);
    }

    #[cfg(not(target_os = "android"))]
    {
        let entry = entry_for_provider(&provider);
        match entry.get_password() {
            Ok(password) => {
                if password.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(password))
                }
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!(
                "Failed to retrieve AI credential for {provider}: {e}"
            )),
        }
    }

    #[cfg(target_os = "android")]
    {
        crate::credential::android_keystore::get_credential(&provider)
    }
}

// ---------------------------------------------------------------------------
// Android Keystore-backed credential storage
// ---------------------------------------------------------------------------

#[cfg(target_os = "android")]
mod android_keystore {
    use jni::JNIEnv;
    use jni::objects::{JClass, JValue};
    use jni::sys::jvm;
    use std::sync::{Mutex, OnceLock};

    static JVM: OnceLock<Mutex<*mut jvm>> = OnceLock::new();

    /// Called from Kotlin (KeystoreCredentialBridge.initKeystore) to pass the
    /// JavaVM to Rust so we can make JNI calls on any thread.
    pub fn init(vm_raw: *mut jvm) {
        let _ = JVM.set(Mutex::new(vm_raw));
    }

    fn attach_env() -> Result<JNIEnv<'static>, String> {
        let vm_ptr = JVM
            .get()
            .ok_or_else(|| "KeystoreCredentialStore not initialized. Call KeystoreCredentialBridge.initKeystore() from MainActivity.onCreate.".to_string())?
            .lock()
            .map_err(|e| format!("JVM mutex error: {e}"))?;
        let vm = unsafe { jni::JavaVM::from_raw(*vm_ptr) }
            .map_err(|e| format!("Failed to reconstruct JavaVM: {e}"))?;
        vm.attach_current_thread()
            .map_err(|e| format!("Failed to attach thread to JVM: {e}"))
    }

    /// Calls `KeystoreCredentialStore.saveCredential(provider, apiKey)` and
    /// returns Ok(()) on success.
    pub fn save_credential(provider: &str, api_key: &str) -> Result<(), String> {
        let mut env = attach_env()?;
        let j_provider = env
            .new_string(provider)
            .map_err(|e| format!("Failed to create provider string: {e}"))?;
        let j_key = env
            .new_string(api_key)
            .map_err(|e| format!("Failed to create API key string: {e}"))?;

        let cls = env
            .find_class("com/kuwushagra/koai/KeystoreCredentialStore")
            .map_err(|e| format!("Failed to find KeystoreCredentialStore class: {e}"))?;

        let result = env
            .call_static_method(
                cls,
                "saveCredential",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[
                    JValue::Object(&j_provider),
                    JValue::Object(&j_key),
                ],
            )
            .map_err(|e| format!("JNI call to saveCredential failed: {e}"))?;

        let success = result
            .z()
            .map_err(|e| format!("Failed to get boolean result from saveCredential: {e}"))?;

        if success {
            Ok(())
        } else {
            Err("Keystore encryption or storage failed".into())
        }
    }

    /// Calls `KeystoreCredentialStore.getCredential(provider)` and returns the
    /// decrypted API key, or None if no credential exists.
    pub fn get_credential(provider: &str) -> Result<Option<String>, String> {
        let mut env = attach_env()?;
        let j_provider = env
            .new_string(provider)
            .map_err(|e| format!("Failed to create provider string: {e}"))?;

        let cls = env
            .find_class("com/kuwushagra/koai/KeystoreCredentialStore")
            .map_err(|e| format!("Failed to find KeystoreCredentialStore class: {e}"))?;

        let result = env
            .call_static_method(
                cls,
                "getCredential",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&j_provider)],
            )
            .map_err(|e| format!("JNI call to getCredential failed: {e}"))?;

        let j_string = result
            .l()
            .map_err(|e| format!("Failed to get string result from getCredential: {e}"))?;

        if j_string.is_null() {
            return Ok(None);
        }

        let rust_string: String = env
            .get_string(j_string)
            .map_err(|e| format!("Failed to convert JNI string: {e}"))?
            .into();

        Ok(Some(rust_string))
    }

    /// Calls `KeystoreCredentialStore.hasCredential(provider)`.
    pub fn has_credential(provider: &str) -> Result<bool, String> {
        let mut env = attach_env()?;
        let j_provider = env
            .new_string(provider)
            .map_err(|e| format!("Failed to create provider string: {e}"))?;

        let cls = env
            .find_class("com/kuwushagra/koai/KeystoreCredentialStore")
            .map_err(|e| format!("Failed to find KeystoreCredentialStore class: {e}"))?;

        let result = env
            .call_static_method(
                cls,
                "hasCredential",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&j_provider)],
            )
            .map_err(|e| format!("JNI call to hasCredential failed: {e}"))?;

        result
            .z()
            .map_err(|e| format!("Failed to get boolean result from hasCredential: {e}"))
    }

    /// Calls `KeystoreCredentialStore.deleteCredential(provider)`.
    pub fn delete_credential(provider: &str) -> Result<(), String> {
        let mut env = attach_env()?;
        let j_provider = env
            .new_string(provider)
            .map_err(|e| format!("Failed to create provider string: {e}"))?;

        let cls = env
            .find_class("com/kuwushagra/koai/KeystoreCredentialStore")
            .map_err(|e| format!("Failed to find KeystoreCredentialStore class: {e}"))?;

        let result = env
            .call_static_method(
                cls,
                "deleteCredential",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&j_provider)],
            )
            .map_err(|e| format!("JNI call to deleteCredential failed: {e}"))?;

        let success = result
            .z()
            .map_err(|e| format!("Failed to get boolean result from deleteCredential: {e}"))?;

        if success {
            Ok(())
        } else {
            Err("Keystore credential deletion failed".into())
        }
    }
}

/// JNI entry point called from Kotlin to pass the JavaVM to Rust.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_kuwushagra_koai_KeystoreCredentialBridge_initKeystore(
    env: JNIEnv,
    _class: JClass,
) {
    if let Ok(vm) = env.get_java_vm() {
        let raw = vm.into_raw();
        android_keystore::init(raw);
    }
}
