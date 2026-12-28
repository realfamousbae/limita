//! GitHub supplies the data. Only the public key embedded at build time can
//! authorize an installer. Manifest fields never become arbitrary URLs.
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use super::{Channel, Error, Package, Progress, VERSION};

pub const RELEASES: &str = "https://github.com/realfamousbae/lcommit-recap/releases";
const MAX_MANIFEST_BYTES: u64 = 128 * 1024;
const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 256;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const IO_TIMEOUT: Duration = Duration::from_secs(8);
const DOWNLOAD_BUFFER_BYTES: usize = 64 * 1024;
const MAX_REDIRECTS: usize = 6;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Signed {
    body: String,
    signature: String,
}

#[derive(Debug)]
pub struct Checked {
    pub signed: Signed,
    pub release: Option<Release>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub notes: Notes,
    assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Notes {
    pub ru: String,
    pub en: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

impl Release {
    pub fn asset(&self, channel: Channel) -> Option<&Asset> {
        let suffix = channel.suffix()?;
        let expected = format!("lcommit-recap-{}-{suffix}", self.version);
        self.assets.iter().find(|item| item.name == expected)
    }

    fn validate_asset(&self, channel: Channel) -> Result<(), Error> {
        let asset = self.asset(channel).ok_or(Error::Unavailable)?;
        if !(1..=MAX_PACKAGE_BYTES).contains(&asset.size) {
            return Err(Error::Invalid);
        }

        let digest = &asset.sha256;
        if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::Invalid);
        }

        Ok(())
    }
}

#[derive(Clone)]
pub struct Feed {
    base: String,
    key: Option<VerifyingKey>,
    pub channel: Channel,
}

impl Feed {
    pub fn official() -> Self {
        Self {
            base: RELEASES.into(),
            key: embedded_key(),
            channel: Channel::current(),
        }
    }

    #[cfg(test)]
    pub(super) fn fixture(base: String, key: VerifyingKey, channel: Channel) -> Self {
        Self {
            base,
            key: Some(key),
            channel,
        }
    }

    fn allowed(&self, url: &Url) -> bool {
        #[cfg(test)]
        if self.base.starts_with("http://127.0.0.1:") && url.as_str().starts_with(&self.base) {
            return true;
        }

        let trusted_host = matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        );
        let https = url.scheme() == "https" && url.port_or_known_default() == Some(443);
        let anonymous = url.username().is_empty() && url.password().is_none();

        trusted_host && https && anonymous
    }

    fn request(&self, path: &str, cancel: Option<&AtomicBool>) -> Result<ureq::Response, Error> {
        let agent = ureq::AgentBuilder::new()
            .user_agent("lcommit-recap")
            .redirects(0)
            .timeout_connect(IO_TIMEOUT)
            .timeout_read(IO_TIMEOUT)
            .timeout_write(IO_TIMEOUT)
            .build();

        let endpoint = format!("{}/{}", self.base, path);
        let mut url = Url::parse(&endpoint).map_err(|_| Error::Invalid)?;

        for _ in 0..=MAX_REDIRECTS {
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(Error::Cancelled);
            }
            if !self.allowed(&url) {
                return Err(Error::Invalid);
            }

            let response = agent.get(url.as_str()).call().map_err(request_error)?;
            if response.status() == 200 {
                return Ok(response);
            }
            if !matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
                return Err(Error::Network);
            }

            let next = response.header("Location").ok_or(Error::Invalid)?;
            url = url.join(next).map_err(|_| Error::Invalid)?;
        }

        Err(Error::Invalid)
    }

    fn text(&self, path: &str, bound: u64) -> Result<String, Error> {
        let response = self.request(path, None)?;
        let mut reader = response.into_reader().take(bound + 1);

        let mut text = String::new();
        let size = reader
            .read_to_string(&mut text)
            .map_err(|_| Error::Network)?;
        if size as u64 > bound {
            return Err(Error::Invalid);
        }

        Ok(text)
    }

    pub fn check(&self) -> Result<Checked, Error> {
        let body = self.text("latest/download/latest.json", MAX_MANIFEST_BYTES)?;
        let signature = if self.channel == Channel::Source && self.key.is_none() {
            String::new()
        } else {
            self.text("latest/download/latest.json.sig", MAX_SIGNATURE_BYTES)?
        };

        let signed = Signed { body, signature };
        let release = self.parse(&signed)?;

        Ok(Checked { signed, release })
    }

    pub fn parse(&self, signed: &Signed) -> Result<Option<Release>, Error> {
        if let Some(key) = &self.key {
            signed.verify(key)?;
        } else if self.channel != Channel::Source {
            return Err(Error::Signature);
        }

        let mut release: Release =
            serde_json::from_str(&signed.body).map_err(|_| Error::Invalid)?;
        let version = Version::parse(&release.version).map_err(|_| Error::Invalid)?;
        let installed = Version::parse(VERSION).map_err(|_| Error::Invalid)?;
        let stable = version.pre.is_empty() && version.build.is_empty();

        if !stable || version <= installed {
            return Ok(None);
        }

        if self.channel != Channel::Source {
            release.validate_asset(self.channel)?;
        } else if self.key.is_none() {
            // Unofficial builds can show a version hint, but no unverified notes.
            release.notes.ru.clear();
            release.notes.en.clear();
            release.date.clear();
        }

        Ok(Some(release))
    }

    pub fn download(&self, signed: &Signed, progress: &Progress) -> Result<Package, Error> {
        if self.key.is_none() || self.channel == Channel::Source {
            return Err(Error::Signature);
        }

        let release = self.parse(signed)?.ok_or(Error::Invalid)?;
        let asset = release.asset(self.channel).ok_or(Error::Unavailable)?;

        let path = format!("download/v{}/{}", release.version, asset.name);
        let start = Instant::now();
        let response = self.request(&path, Some(&progress.cancel))?;

        let temp = super::install::staging_directory(None).map_err(|_| Error::Storage)?;
        let location = temp.path().join(&asset.name);
        let output = std::fs::File::create_new(&location).map_err(|_| Error::Storage)?;

        let reader = response.into_reader();
        let digest = save_download(reader, output, asset, progress, start)?;

        Ok(Package {
            temp,
            location,
            digest,
            channel: self.channel,
            version: release.version,
        })
    }
}

fn request_error(error: ureq::Error) -> Error {
    match error {
        ureq::Error::Status(404, _) => Error::Unavailable,
        _ => Error::Network,
    }
}

fn embedded_key() -> Option<VerifyingKey> {
    let encoded = option_env!("LCOMMIT_UPDATE_PUBLIC_KEY")?;
    let bytes = STANDARD.decode(encoded.trim()).ok()?;
    let key: [u8; 32] = bytes.try_into().ok()?;

    VerifyingKey::from_bytes(&key).ok()
}

impl Signed {
    fn verify(&self, key: &VerifyingKey) -> Result<(), Error> {
        let bytes = STANDARD
            .decode(self.signature.trim())
            .map_err(|_| Error::Signature)?;
        let signature = Signature::from_slice(&bytes).map_err(|_| Error::Signature)?;

        key.verify_strict(self.body.as_bytes(), &signature)
            .map_err(|_| Error::Signature)
    }
}

fn save_download(
    mut reader: impl Read,
    mut output: std::fs::File,
    asset: &Asset,
    progress: &Progress,
    started: Instant,
) -> Result<String, Error> {
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut buffer = [0; DOWNLOAD_BUFFER_BYTES];

    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }

        if started.elapsed() > DOWNLOAD_TIMEOUT {
            return Err(Error::Network);
        }

        let count = reader.read(&mut buffer).map_err(|_| Error::Network)?;
        if count == 0 {
            break;
        }

        received += count as u64;
        if received > asset.size {
            return Err(Error::Integrity);
        }

        let chunk = &buffer[..count];
        hash.update(chunk);
        output.write_all(chunk).map_err(|_| Error::Storage)?;
        progress.received.store(received, Ordering::Relaxed);
    }

    output.sync_all().map_err(|_| Error::Storage)?;
    let digest = format!("{:x}", hash.finalize());
    if received != asset.size || !digest.eq_ignore_ascii_case(&asset.sha256) {
        return Err(Error::Integrity);
    }

    Ok(digest)
}
