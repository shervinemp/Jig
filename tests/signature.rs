//! Ed25519 signature round-trips and rejection cases.

use std::fs;

use base64::Engine;
use ed25519_dalek::SigningKey;
use serde_json::json;
use skillbuild::signature;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skillbuild-sig-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn signature_roundtrip_and_tamper_rejection() {
    let manifest = "name: demo\ndescription: demo skill\nversion: \"1.0.0\"\nformat: \"1.0\"\n";
    let entry = json!({ "integrity": "sha256-abc", "version": "1.0.0" });
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let public = base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes());

    let signature_b64 = signature::sign(manifest, &entry, &key);
    signature::verify(manifest, &entry, &signature_b64, &public).unwrap();

    let tampered = manifest.replace("demo skill", "evil skill");
    assert!(signature::verify(&tampered, &entry, &signature_b64, &public).is_err());

    let other_entry = json!({ "integrity": "sha256-def", "version": "1.0.0" });
    assert!(signature::verify(manifest, &other_entry, &signature_b64, &public).is_err());
}

#[test]
fn crlf_manifest_normalizes_before_verifying() {
    let lf = "name: demo\ndescription: d\n";
    let crlf = "name: demo\r\ndescription: d\r\n";
    let entry = json!({ "integrity": "sha256-abc" });
    let key = SigningKey::from_bytes(&[9u8; 32]);
    let public = base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes());
    let signature_b64 = signature::sign(lf, &entry, &key);
    signature::verify(crlf, &entry, &signature_b64, &public).unwrap();
}

#[test]
fn signature_files_load() {
    let dir = temp_dir("files");
    fs::write(
        dir.join(signature::SIGNATURE_FILE),
        r#"{"keyId":"acme","signature":"AAAA"}"#,
    )
    .unwrap();
    let sig = signature::load_signature(&dir).unwrap().unwrap();
    assert_eq!(sig.key_id, "acme");

    fs::write(
        dir.join(signature::KEYS_FILE),
        r#"{"keys":{"acme":"AAAA"}}"#,
    )
    .unwrap();
    let keys = signature::load_keys(&dir).unwrap();
    assert_eq!(keys.get("acme").map(String::as_str), Some("AAAA"));
    let _ = fs::remove_dir_all(&dir);
}
