//! Ed25519 signatures over update listings. The release tool signs, the app verifies.
use crate::{Error, Result, hash, manifest::UpdatePlatform};
use ed25519_dalek::{
    Signature, Signer, SigningKey, VerifyingKey,
    pkcs8::{
        DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, KeypairBytes,
        spki::der::pem::LineEnding,
    },
};

pub(crate) const INVALID_SIGNATURE: &str = "the update signature is not valid for this app";

/// Version, platform and arch are signed, so an old or foreign file can't be relisted as this update.
pub(crate) struct SignedFields<'a> {
    /// Per-app string, so one app's signatures never verify for another app sharing the key.
    pub context: &'a str,
    pub version: &'a str,
    pub platform: UpdatePlatform,
    pub arch: &'a str,
    pub name: &'a str,
    pub sha512: &'a str,
    pub size: u64,
}

impl SignedFields<'_> {
    fn message(&self) -> Vec<u8> {
        let size = self.size.to_string();
        [
            self.context,
            self.version,
            self.platform.as_str(),
            self.arch,
            self.name,
            self.sha512,
            &size,
        ]
        .join("\n")
        .into_bytes()
    }

    pub fn sign(&self, key: &SigningKey) -> String {
        hash::base64(key.sign(&self.message()).to_bytes())
    }

    pub fn verify(&self, public_key_pem: &str, signature: &str) -> Result<()> {
        let key = parse_public_key(public_key_pem)?;
        hash::decode_base64(signature)
            .and_then(|bytes| Signature::from_slice(&bytes).ok())
            .and_then(|signature| key.verify_strict(&self.message(), &signature).ok())
            .ok_or_else(|| Error::new(INVALID_SIGNATURE))
    }
}

pub(crate) fn parse_public_key(pem: &str) -> Result<VerifyingKey> {
    VerifyingKey::from_public_key_pem(&normalize_pem(pem))
        .map_err(|_| Error::new("the update public key is not an Ed25519 key"))
}

pub(crate) fn parse_private_key(pem: &str) -> Result<SigningKey> {
    // The parser's own error could quote key material.
    SigningKey::from_pkcs8_pem(&normalize_pem(pem))
        .map_err(|_| Error::new("the update signing key is not an Ed25519 key"))
}

/// Git may check a committed key out with CRLF line endings.
fn normalize_pem(pem: &str) -> String {
    format!("{}\n", pem.replace("\r\n", "\n").trim())
}

/// A new key pair as PKCS#8 and SPKI PEM text.
pub(crate) fn generate_key_pair() -> Result<(String, String)> {
    let failed = |_| Error::new("the key pair could not be encoded");
    let mut seed = [0; ed25519_dalek::SECRET_KEY_LENGTH];
    getrandom::fill(&mut seed)
        .map_err(|error| Error::new(format!("no system randomness: {error}")))?;
    let key = SigningKey::from_bytes(&seed);
    // OpenSSL and Node read only PKCS#8 v1, which omits the public half.
    let private = KeypairBytes {
        secret_key: seed,
        public_key: None,
    }
    .to_pkcs8_pem(LineEnding::LF)
    .map_err(failed)?;
    let public = key
        .verifying_key()
        .to_public_key_pem(LineEnding::LF)
        .map_err(|_| Error::new("the key pair could not be encoded"))?;
    Ok((private.to_string(), public))
}
