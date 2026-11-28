use super::*;

// Vecteurs produits par minisign 0.12 avec une clé jetable (jamais utilisée en release).
pub(crate) const TEST_PUBLIC_KEY: &str = "untrusted comment: minisign public key 3DD43312A4E330EE\nRWTuMOOkEjPUPTcU45vIarSLf4IsDkTCXym7DTU5Q0jRBYf6qRq2h6+z\n";
pub(crate) const OTHER_PUBLIC_KEY: &str = "untrusted comment: minisign public key CBB6DF5990C49906\nRWQGmcSQWd+2y55vK8mISoaSuY9OEN9a2sMZ+fNWVNYpwPis1fmfU+p0\n";
pub(crate) const PAYLOAD: &[u8] = b"Abcom update payload\n";
pub(crate) const SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRUTuMOOkEjPUPUDnQwtbkqyk8ZkYwE4TRSFvu0dXUCcrreQItt9/pE+lN2inxYPKK+O5WrE5DaKHBh1Ad85jj4mn7rhximmdrQw=\ntrusted comment: abcom 1.0.0-beta.5 abcom-linux-x86_64.tar.gz\njWGNkWKrGqqe6jJEMMmVTFPqgQclR/dN2eiI3tuhsn1hFqI5zRd+k67LjD4Ds+fv/Rl8E7GCEwPCUXZ0WEf2DQ==\n";

fn key(text: &str) -> PublicKey {
    PublicKey::parse(text).expect("clé de test lisible")
}

#[test]
fn minisign_signature_verifies_with_its_key_and_exposes_the_trusted_comment() {
    let file = SignatureFile::parse(SIGNATURE).unwrap();
    assert_eq!(
        file.trusted_comment(),
        "abcom 1.0.0-beta.5 abcom-linux-x86_64.tar.gz"
    );
    assert_eq!(file.verify(&[key(TEST_PUBLIC_KEY)], PAYLOAD), Ok(()));
}

#[test]
fn altered_content_is_rejected() {
    let file = SignatureFile::parse(SIGNATURE).unwrap();
    let result = file.verify(&[key(TEST_PUBLIC_KEY)], &b"Abcom update payload!\n"[..]);
    assert_eq!(result, Err(SignatureError::Invalid));
}

#[test]
fn a_signature_from_another_key_is_rejected() {
    let file = SignatureFile::parse(SIGNATURE).unwrap();
    let result = file.verify(&[key(OTHER_PUBLIC_KEY)], PAYLOAD);
    assert_eq!(result, Err(SignatureError::UnknownKey));
}

#[test]
fn an_edited_trusted_comment_breaks_the_global_signature() {
    let forged = SIGNATURE.replace("1.0.0-beta.5", "9.9.9");
    let file = SignatureFile::parse(&forged).unwrap();
    assert_eq!(
        file.trusted_comment(),
        "abcom 9.9.9 abcom-linux-x86_64.tar.gz"
    );
    assert_eq!(
        file.verify(&[key(TEST_PUBLIC_KEY)], PAYLOAD),
        Err(SignatureError::Invalid)
    );
}

#[test]
fn malformed_files_and_legacy_signatures_are_refused() {
    assert!(PublicKey::parse("untrusted comment: vide\n").is_err());
    assert!(SignatureFile::parse("untrusted comment: x\nRWQ=\n").is_err());
    // Ancien format « Ed » (signature du fichier entier) : refusé.
    let mut lines: Vec<String> = SIGNATURE.lines().map(str::to_string).collect();
    let mut raw = base64::engine::general_purpose::STANDARD
        .decode(&lines[1])
        .unwrap();
    raw[1] = b'd';
    lines[1] = base64::engine::general_purpose::STANDARD.encode(raw);
    assert!(SignatureFile::parse(&lines.join("\n")).is_err());
}

#[test]
fn built_in_keys_are_either_real_keys_or_reserved_placeholders() {
    for text in TRUSTED_KEYS {
        let placeholder = text
            .lines()
            .all(|line| line.starts_with("untrusted comment:"));
        assert!(
            placeholder || PublicKey::parse(text).is_ok(),
            "clé intégrée : {text}"
        );
    }
}
