//! One signed `update-<platform>.json` per platform in each release.
use crate::{Error, Result, error::bail, hash::sha512, signing::SignedFields};
use serde::{Deserialize, Serialize};
use std::io::Read;

/// JavaScript peers read sizes as doubles, so larger integers lose precision.
pub(crate) const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdatePlatform {
    Win32,
    Darwin,
    Linux,
}

/// Metadata is small. The cap bounds memory for a misbehaving server.
pub(crate) const MAX_METADATA_BYTES: u64 = 64 * 1024 * 1024;

/// Reads a manifest, index or GitHub answer. Apps and the release tool share the limit.
pub(crate) fn read_metadata(source: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    source
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_METADATA_BYTES {
        bail!("the update metadata is oversized");
    }
    Ok(bytes)
}

/// GitHub's state for a finished upload. A failed one can leave an empty asset behind.
pub(crate) const ASSET_UPLOADED: &str = "uploaded";

pub(crate) const UPDATE_PLATFORMS: [UpdatePlatform; 3] = [
    UpdatePlatform::Win32,
    UpdatePlatform::Darwin,
    UpdatePlatform::Linux,
];

impl UpdatePlatform {
    pub fn current() -> Option<Self> {
        match std::env::consts::OS {
            "windows" => Some(Self::Win32),
            "macos" => Some(Self::Darwin),
            "linux" => Some(Self::Linux),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Win32 => "win32",
            Self::Darwin => "darwin",
            Self::Linux => "linux",
        }
    }
    pub(crate) fn manifest_name(self) -> String {
        format!("update-{}.json", self.as_str())
    }
    /// Indexes and bundle packs share this prefix.
    pub(crate) fn asset_prefix(self) -> String {
        format!("update-{}-", self.as_str())
    }
    pub(crate) fn index_name(self, arch: &str) -> String {
        format!("{}{arch}.index", self.asset_prefix())
    }
}

/// The running architecture under the names Node uses in published manifests.
pub(crate) fn current_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFile {
    pub arch: String,
    /// The release asset's name.
    pub name: String,
    /// Base64 SHA-512 of the file.
    pub sha512: String,
    pub size: u64,
    /// Base64 Ed25519 signature over the listing.
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub platform: UpdatePlatform,
    pub files: Vec<UpdateFile>,
}

impl UpdateFile {
    /// Checks the signature over this listing and the manifest it came in.
    pub(crate) fn verify(
        &self,
        manifest: &UpdateManifest,
        context: &str,
        public_key: &str,
    ) -> Result<()> {
        let fields = SignedFields {
            context,
            version: &manifest.version,
            platform: manifest.platform,
            arch: &self.arch,
            name: &self.name,
            sha512: &self.sha512,
            size: self.size,
        };
        fields.verify(public_key, &self.signature)
    }

    /// Whether these are the contents the listing names.
    pub(crate) fn describes(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && sha512(bytes) == self.sha512
    }
}

/// The manifest of one release and platform. Signatures are checked per file.
pub(crate) fn manifest_for(
    text: &[u8],
    version: &str,
    platform: UpdatePlatform,
) -> Result<UpdateManifest> {
    let manifest = parse_manifest(text)?;
    if manifest.version != version || manifest.platform != platform {
        bail!(
            "release {version} carries a manifest for {} {}",
            manifest.platform.as_str(),
            manifest.version
        );
    }
    Ok(manifest)
}

/// Checks the shape only. Signatures are checked separately.
pub(crate) fn parse_manifest(text: &[u8]) -> Result<UpdateManifest> {
    let manifest: UpdateManifest = serde_json::from_slice(text)
        .map_err(|error| Error::new(format!("the update manifest is malformed: {error}")))?;
    if manifest.version.is_empty() {
        bail!("the update manifest is malformed: empty version");
    }
    for file in &manifest.files {
        let texts = [&file.arch, &file.name, &file.sha512, &file.signature];
        if texts.into_iter().any(String::is_empty) || file.size > MAX_SAFE_INTEGER {
            bail!("the update manifest lists a malformed file");
        }
    }
    Ok(manifest)
}

#[test]
fn malformed_manifests_are_rejected() {
    for text in [
        r#"{"version":"1","platform":"beos","files":[]}"#,
        r#"{"version":"1","platform":"linux","files":[{"arch":"x64"}]}"#,
        r#"{"version":"","platform":"linux","files":[]}"#,
        r#"{"version":"1","platform":"linux","files":[{"arch":"","name":"a","sha512":"b","size":1,"signature":"c"}]}"#,
        r#"{"version":"1","platform":"linux","files":[{"arch":"x64","name":"a","sha512":"b","size":-1,"signature":"c"}]}"#,
        "null",
    ] {
        let error = parse_manifest(text.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("malformed"), "{error}");
    }
}
