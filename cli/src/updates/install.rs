use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use super::feed::RELEASES;

// The release pipeline builds each channel separately. A developer build
// never inherits permission to replace a file from its location alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Source,
    Portable,
    System,
}

impl Channel {
    pub fn current() -> Self {
        match (option_env!("LCOMMIT_DISTRIBUTION"), std::env::consts::OS) {
            (Some("portable"), "linux" | "macos" | "windows") => Self::Portable,
            (Some("pkg"), "macos") | (Some("msi"), "windows") | (Some("deb"), "linux") => {
                Self::System
            }
            _ => Self::Source,
        }
    }

    pub fn suffix(self) -> Option<&'static str> {
        match (self, std::env::consts::OS, std::env::consts::ARCH) {
            (Self::System, "windows", "x86_64") => Some("windows-x64.msi"),
            (Self::System, "linux", "x86_64") => Some("linux-amd64.deb"),
            (Self::System, "macos", "x86_64" | "aarch64") => Some("macos-universal.pkg"),
            (Self::Portable, "windows", "x86_64") => Some("windows-x64.zip"),
            (Self::Portable, "linux", "x86_64") => Some("linux-x64.tar.gz"),
            (Self::Portable, "macos", "x86_64") => Some("macos-x64.tar.gz"),
            (Self::Portable, "macos", "aarch64") => Some("macos-arm64.tar.gz"),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Source => "Cargo / source",
            Self::System => self.suffix().unwrap_or("System"),
            Self::Portable => "Portable",
        }
    }
}

pub struct Package {
    pub(super) temp: tempfile::TempDir,
    pub(super) location: PathBuf,
    pub(super) digest: String,
    pub(super) channel: Channel,
    pub version: String,
}

pub(super) fn staging_directory(parent: Option<&Path>) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".lcommit-recap-");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }

    match parent {
        Some(path) => builder.tempdir_in(path),
        None => builder.tempdir(),
    }
}

impl Package {
    pub fn install(self, memory: bool) -> io::Result<()> {
        // A minimized download may have waited on disk before handoff.
        self.verify_staged_file()?;

        match self.channel {
            Channel::Source => Err(io::Error::other("Use the original installation method")),
            Channel::System => system_install(self),
            Channel::Portable => self.replace(memory),
        }
    }

    fn verify_staged_file(&self) -> io::Result<()> {
        if self.location.parent() != Some(self.temp.path()) || self.location.is_symlink() {
            return Err(invalid_archive());
        }

        let mut file = File::open(&self.location)?;
        let mut hash = Sha256::new();
        io::copy(&mut file, &mut hash)?;

        let actual = format!("{:x}", hash.finalize());
        if actual != self.digest {
            return Err(io::Error::other("Package checksum mismatch"));
        }

        Ok(())
    }

    fn replace(&self, memory: bool) -> io::Result<()> {
        let current = std::env::current_exe()?;
        let directory = current.parent().ok_or_else(invalid_archive)?;
        let stage = staging_directory(Some(directory))?;

        let candidate = stage.path().join(executable());
        unpack(&self.location, &candidate)?;
        verify_version(&candidate, &self.version)?;

        let backup = stage.path().join("previous");
        fs::copy(&current, &backup)?;

        let Err(failure) = replace_and_launch(&candidate, &current, memory) else {
            return Ok(());
        };

        // After a Unix rename current_exe() may already refer to the deleted
        // inode. The backup and saved path are on one volume.
        if fs::rename(&backup, &current).is_err() {
            let recovery = stage.keep();
            return Err(io::Error::other(format!(
                "Restore failed. Backup: {}",
                recovery.display()
            )));
        }

        Err(failure)
    }
}

fn verify_version(binary: &Path, version: &str) -> io::Result<()> {
    let probe = Command::new(binary).arg("--version").output()?;
    let expected = format!("lcommit-recap {version}");
    if !probe.status.success() || probe.stdout.trim_ascii() != expected.as_bytes() {
        return Err(invalid_archive());
    }

    Ok(())
}

fn replace_and_launch(candidate: &Path, current: &Path, memory: bool) -> io::Result<()> {
    self_replace::self_replace(candidate)?;

    let mut launch = Command::new(current);
    if memory {
        launch.arg("--memory");
    }

    // The parent no longer owns the terminal or the vault. Keep the shell
    // waiting while the replacement uses the same interactive terminal.
    let mut child = launch.spawn()?;
    let _ = child.wait();
    Ok(())
}

fn invalid_archive() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid update archive")
}

fn executable() -> &'static str {
    if cfg!(windows) {
        "lcommit-recap.exe"
    } else {
        "lcommit-recap"
    }
}

fn extract_binary(source: impl Read, target: &Path) -> io::Result<()> {
    const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;

    let mut output = File::create_new(target)?;
    let mut limited = source.take(MAX_BINARY_BYTES + 1);
    let size = io::copy(&mut limited, &mut output)?;
    if size == 0 || size > MAX_BINARY_BYTES {
        return Err(invalid_archive());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        output.set_permissions(fs::Permissions::from_mode(0o755))?;
    }

    output.sync_all()
}

#[cfg(unix)]
fn unpack(path: &Path, target: &Path) -> io::Result<()> {
    let source = flate2::read::GzDecoder::new(File::open(path)?);
    let mut archive = tar::Archive::new(source);
    let expected = Path::new(executable());

    for entry in archive.entries()? {
        let entry = entry?;
        let is_executable = entry.path()?.as_ref() == expected;
        if is_executable && entry.header().entry_type().is_file() {
            return extract_binary(entry, target);
        }
    }

    Err(invalid_archive())
}

#[cfg(windows)]
fn unpack(path: &Path, target: &Path) -> io::Result<()> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| invalid_archive())?;
    archive
        .validate_header_consistency()
        .map_err(|_| invalid_archive())?;

    let entry = archive
        .by_name(executable())
        .map_err(|_| invalid_archive())?;
    if !entry.is_file() || entry.is_symlink() {
        return Err(invalid_archive());
    }

    extract_binary(entry, target)
}

#[cfg(target_os = "macos")]
fn system_install(package: Package) -> io::Result<()> {
    let status = Command::new("/usr/bin/open")
        .args(["-W", "-a", "Installer"])
        .arg(&package.location)
        .status()?;
    check_launcher(status)
}

#[cfg(target_os = "linux")]
fn system_install(package: Package) -> io::Result<()> {
    let launcher = if Path::new("/usr/bin/pkexec").is_file() {
        "/usr/bin/pkexec"
    } else {
        "/usr/bin/sudo"
    };

    let status = Command::new(launcher)
        .args(["/usr/bin/dpkg", "--install"])
        .arg(&package.location)
        .status()?;
    check_launcher(status)
}

#[cfg(unix)]
fn check_launcher(status: std::process::ExitStatus) -> io::Result<()> {
    if !status.success() {
        return Err(io::Error::other("Installer cancelled or failed"));
    }

    Ok(())
}

#[cfg(windows)]
fn windows_dir() -> io::Result<PathBuf> {
    let path = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or_else(invalid_archive)?;
    if !path.is_absolute() {
        return Err(invalid_archive());
    }

    Ok(path)
}

#[cfg(windows)]
fn system_install(package: Package) -> io::Result<()> {
    // Exit immediately so Windows Installer can replace the running image.
    // msiexec still needs its input after this process exits.
    let command = windows_dir()?.join("System32/msiexec.exe");
    let installer = Command::new(command)
        .arg("/i")
        .arg(&package.location)
        .arg("/norestart")
        .spawn()?;

    reap(installer);
    let _ = package.temp.keep();
    Ok(())
}

pub fn open_release() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let launcher = PathBuf::from("/usr/bin/open");
    #[cfg(target_os = "linux")]
    let launcher = PathBuf::from("/usr/bin/xdg-open");
    #[cfg(windows)]
    let launcher = windows_dir()?.join("explorer.exe");

    let browser = Command::new(launcher)
        .arg(format!("{RELEASES}/latest"))
        .spawn()?;
    reap(browser);
    Ok(())
}

fn reap(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}
