mod tests {
    use koai_lib::credential::{
        delete_ai_credential, get_ai_credential, has_ai_credential, save_ai_credential,
    };

    /// Test provider prefix — never collides with real provider IDs
    /// used by the application (openai, anthropic, google, custom).
    const TEST_PREFIX: &str = "__koai_test__";

    /// RAII cleanup guard: deletes the test credential on drop,
    /// even if a test assertion panics.
    struct CredentialGuard {
        provider: String,
    }

    impl Drop for CredentialGuard {
        fn drop(&mut self) {
            let _ = delete_ai_credential(self.provider.clone());
        }
    }

    fn test_provider(name: &str) -> String {
        format!("{TEST_PREFIX}{name}")
    }

    fn new_guard(provider: &str) -> CredentialGuard {
        CredentialGuard {
            provider: provider.to_string(),
        }
    }

    #[test]
    fn test_save_and_retrieve_credential() {
        let provider = test_provider("openai");
        let _guard = new_guard(&provider);

        // Save a credential
        let result = save_ai_credential(provider.clone(), "sk-test1234567890abcdef".to_string());
        assert!(result.is_ok(), "save_ai_credential should succeed");

        // Verify it exists
        let has_result = has_ai_credential(provider.clone());
        assert!(has_result.is_ok());
        assert!(has_result.unwrap(), "credential should exist after saving");

        // Verify retrieval returns exact value
        let get_result = get_ai_credential(&provider);
        assert!(get_result.is_ok());
        assert_eq!(
            get_result.unwrap(),
            Some("sk-test1234567890abcdef".to_string()),
            "retrieved credential should match saved value"
        );
    }

    #[test]
    fn test_credential_provider_isolation() {
        let openai = test_provider("openai");
        let anthropic = test_provider("anthropic");
        let _openai_guard = new_guard(&openai);
        let _anthropic_guard = new_guard(&anthropic);

        // Save credentials for both providers
        let r1 = save_ai_credential(openai.clone(), "sk-openai-test-key".to_string());
        assert!(r1.is_ok());
        let r2 = save_ai_credential(anthropic.clone(), "sk-ant-test-key".to_string());
        assert!(r2.is_ok());

        // Each provider must return its own credential
        let o = get_ai_credential(&openai).unwrap();
        let a = get_ai_credential(&anthropic).unwrap();
        assert_eq!(o, Some("sk-openai-test-key".to_string()));
        assert_eq!(a, Some("sk-ant-test-key".to_string()));

        // They must be distinct
        assert_ne!(o, a);

        // has_ai_credential must report both as present
        assert!(has_ai_credential(openai.clone()).unwrap());
        assert!(has_ai_credential(anthropic.clone()).unwrap());
    }

    #[test]
    fn test_has_no_credential_when_none_saved() {
        let provider = test_provider("nonexistent");
        let result = has_ai_credential(provider.clone());
        assert!(result.is_ok());
        // Must assert false — no credential was ever saved for this provider
        assert!(
            !result.unwrap(),
            "no credential should exist for unsaved provider"
        );
    }

    #[test]
    fn test_get_credential_returns_none_for_unknown_provider() {
        let result = get_ai_credential(test_provider("nonexistent_provider").as_str());
        assert!(result.is_ok());
        assert!(
            result.unwrap().is_none(),
            "should return None for provider with no credential"
        );
    }

    #[test]
    fn test_delete_credential() {
        let provider = test_provider("google");
        let _guard = new_guard(&provider);

        // Save then verify it exists
        assert!(save_ai_credential(provider.clone(), "AIza-test-key".to_string()).is_ok());
        assert!(
            has_ai_credential(provider.clone()).unwrap(),
            "credential should exist before deletion"
        );

        // Delete via explicit call (not relying on guard)
        assert!(
            delete_ai_credential(provider.clone()).is_ok(),
            "delete_ai_credential should succeed"
        );

        // Verify it is actually gone after deletion
        assert!(
            !has_ai_credential(provider.clone()).unwrap(),
            "credential should not exist after deletion"
        );

        // Guard will attempt deletion again — must not error on NoEntry
    }

    #[test]
    fn test_empty_provider_error() {
        let save_result = save_ai_credential("".to_string(), "key".to_string());
        assert!(
            save_result.is_err(),
            "saving with empty provider should fail"
        );

        let has_result = has_ai_credential("".to_string());
        assert!(has_result.is_err(), "checking empty provider should fail");

        // get_ai_credential returns Ok(None) for empty provider
        let get_result = get_ai_credential("");
        assert!(
            get_result.is_ok(),
            "getting credential for empty provider should return Ok(None)"
        );
        assert!(get_result.unwrap().is_none());
    }

    #[test]
    fn test_empty_api_key_error() {
        let save_result = save_ai_credential(test_provider("openai").to_string(), "".to_string());
        assert!(
            save_result.is_err(),
            "saving with empty API key should fail"
        );
    }

    #[test]
    fn test_credential_trimming() {
        let provider = test_provider("openai");
        let _guard = new_guard(&provider);

        // Save with whitespace in both provider and key
        let result = save_ai_credential(format!("  {provider}  "), "  sk-test-key  ".to_string());
        assert!(result.is_ok(), "should trim provider and key");

        // The trimmed provider should be retrievable
        let trimmed = provider.trim();
        let cred = get_ai_credential(trimmed).unwrap();
        assert_eq!(
            cred,
            Some("sk-test-key".to_string()),
            "trimmed key should match"
        );
    }
}
