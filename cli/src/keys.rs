//! Discover public OpenSSH identities for profile labels. No SSH process or agent.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const MAX_PUBLIC_BYTES: u64 = 16 * 1024;
const ED25519_PUBLIC_BYTES: usize = 32;

pub fn public_keys() -> Vec<(String, String)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    keys_in(&home.join(".ssh"))
}

fn keys_in(dir: &Path) -> Vec<(String, String)> {
    let Ok(meta) = dir.symlink_metadata() else {
        return Vec::new();
    };
    if !meta.is_dir() {
        return Vec::new();
    }
    #[cfg(windows)]
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Vec::new();
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys = entries
        .flatten()
        .filter_map(read_public_key)
        .collect::<Vec<_>>();
    keys.sort_unstable();
    keys
}

fn read_public_key(entry: fs::DirEntry) -> Option<(String, String)> {
    let name = entry.file_name().into_string().ok()?;
    if !name.ends_with(".pub") || name.chars().any(char::is_control) {
        return None;
    }
    if !entry.file_type().ok()?.is_file() {
        return None;
    }

    let file = open_public_file(&entry.path())?;
    let mut raw = Zeroizing::new(Vec::new());
    file.take(MAX_PUBLIC_BYTES + 1).read_to_end(&mut raw).ok()?;
    if raw.len() as u64 > MAX_PUBLIC_BYTES {
        return None;
    }

    let text = std::str::from_utf8(&raw).ok()?;
    Some((name, fingerprint(text)?))
}

fn open_public_file(path: &Path) -> Option<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Protect against a symlink or FIFO substituted after enumeration.
        #[cfg(target_os = "macos")]
        let no_follow = libc::O_NOFOLLOW_ANY;
        #[cfg(not(target_os = "macos"))]
        let no_follow = libc::O_NOFOLLOW;
        options.custom_flags(no_follow | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);

    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_PUBLIC_BYTES {
        return None;
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
        return None;
    }
    #[cfg(windows)]
    if !single_regular_file(&file) {
        return None;
    }

    Some(file)
}

#[cfg(windows)]
fn single_regular_file(file: &File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };

    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the File owns the handle for the duration of this call.
    let read = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    read != 0
        && info.nNumberOfLinks == 1
        && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

fn fingerprint(text: &str) -> Option<String> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let mut fields = lines.next()?.split_ascii_whitespace();
    if lines.next().is_some() {
        return None;
    }

    let kind = fields.next()?;
    let encoded = fields.next()?;
    let blob = STANDARD
        .decode(encoded)
        .or_else(|_| STANDARD_NO_PAD.decode(encoded))
        .ok()?;
    validate_blob(kind, &blob)?;

    let sha256 = STANDARD_NO_PAD.encode(Sha256::digest(&blob));
    Some(format!("SHA256:{sha256}"))
}

// OpenSSH fingerprints cover the binary blob, never the filename or comment.
// Check field boundaries and types, without trying to verify possession of a key.
fn validate_blob(kind: &str, mut data: &[u8]) -> Option<()> {
    if ssh_string(&mut data)? != kind.as_bytes() {
        return None;
    }

    match kind {
        "ssh-ed25519" | "sk-ssh-ed25519@openssh.com" => {
            let public_key = ssh_string(&mut data)?;
            if public_key.len() != ED25519_PUBLIC_BYTES {
                return None;
            }
        }
        "ssh-rsa" | "ssh-dss" => {
            // RSA carries e and n, DSS carries p, q, g and y.
            let fields = if kind == "ssh-rsa" { 2 } else { 4 };
            for _ in 0..fields {
                positive_integer(ssh_string(&mut data)?)?;
            }
        }
        "ecdsa-sha2-nistp256"
        | "ecdsa-sha2-nistp384"
        | "ecdsa-sha2-nistp521"
        | "sk-ecdsa-sha2-nistp256@openssh.com" => validate_point(kind, &mut data)?,
        _ => {
            return None;
        }
    }

    if kind.starts_with("sk-") {
        let _application = ssh_string(&mut data)?;
    }
    data.is_empty().then_some(())
}

fn positive_integer(integer: &[u8]) -> Option<()> {
    // In an SSH mpint a leading zero is only valid to clear the sign bit.
    const SIGN: u8 = 0x80;
    if integer[0] & SIGN != 0 {
        return None;
    }
    if integer[0] == 0 && *integer.get(1)? < SIGN {
        return None;
    }
    Some(())
}

fn validate_point(kind: &str, data: &mut &[u8]) -> Option<()> {
    let curve = std::str::from_utf8(ssh_string(data)?).ok()?;
    let coordinate_bytes = match curve {
        "nistp256" => 32,
        "nistp384" => 48,
        "nistp521" => 66,
        _ => {
            return None;
        }
    };

    let point = ssh_string(data)?;
    let coordinates = match point[0] {
        2 | 3 => 1,
        4 => 2,
        _ => {
            return None;
        }
    };
    let expected = 1 + coordinate_bytes * coordinates;
    (kind.contains(curve) && point.len() == expected).then_some(())
}

fn ssh_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (size, remaining) = input.split_at_checked(4)?;
    let len = u32::from_be_bytes(size.try_into().ok()?) as usize;
    let (field, rest) = remaining.split_at_checked(len)?;
    *input = rest;
    (!field.is_empty()).then_some(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic public bytes and the corresponding output of ssh-keygen -lf -.
    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDAxMjM0NTY3ODlhYmNkZWYwMTIzNDU2Nzg5YWJjZGVm";
    const PRINT: &str = "SHA256:r0jjAatH+rPa97KMRB4yEkCq0GlcmkYyacWqmoyiTwI";

    #[test]
    fn matches_openssh_without_exposing_comments() {
        let line = format!("  {KEY}  example comment\r\n");
        assert_eq!(fingerprint(&line).as_deref(), Some(PRINT));
    }

    #[test]
    fn rejects_malformed_ambiguous_and_unknown_keys() {
        assert!(fingerprint("ssh-ed25519 /////w==").is_none());
        assert!(fingerprint("ssh-ed25519 not-a-key").is_none());
        assert!(fingerprint(&KEY.replace("ssh-ed25519", "ssh-rsa")).is_none());

        assert!(fingerprint(&format!("{KEY}\n{KEY}")).is_none());
        assert!(fingerprint(&format!("{KEY}AAAA")).is_none());
        assert!(fingerprint("-----BEGIN OPENSSH PRIVATE KEY-----").is_none());
    }

    #[test]
    fn discovers_only_small_regular_pub_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();

        fs::write(root.join("a.pub"), KEY).unwrap();
        fs::write(root.join("other"), KEY).unwrap();
        fs::write(root.join("bad.pub"), "bad").unwrap();

        let huge = format!("{KEY} {}", "x".repeat(MAX_PUBLIC_BYTES as usize));
        fs::write(root.join("big.pub"), huge).unwrap();

        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("other"), root.join("alias.pub")).unwrap();
        fs::hard_link(root.join("other"), root.join("linked.pub")).unwrap();

        assert_eq!(keys_in(&root), [("a.pub".to_owned(), PRINT.to_owned())]);
    }
}
