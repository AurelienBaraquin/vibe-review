//! Sealed bundles for remote agents (SPEC EXP-05, §7).
//!
//! A review folder becomes one file: `tar.gz`, then encrypted exactly like
//!
//! ```sh
//! openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256 -salt -pass pass:<key>
//! ```
//!
//! so any machine with stock `openssl` (or Node) can open it. The key and the
//! SHA-256 of the sealed file travel only in the pasted command: whoever carries
//! the file (a tunnel, a git host) sees random bytes, and a changed file is
//! refused before decryption (CBC alone is not authenticated; the hash is).
//!
//! The audio recording is never sealed: audio stays on the user's computer.

use std::{
    io::{self, Read},
    path::Path,
};

use aes::cipher::{block_padding::Pkcs7, BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use base64::Engine;
use sha2::{Digest, Sha256};

/// PBKDF2 rounds, as passed to `openssl enc -iter`.
pub const ITERATIONS: u32 = 100_000;
const MAGIC: &[u8; 8] = b"Salted__";

/// Files and folders of a review that are sent to the agent.
const SENT: [&str; 4] = ["review.md", "meta.json", "captures", "replays"];

type Enc = cbc::Encryptor<aes::Aes256>;
type Dec = cbc::Decryptor<aes::Aes256>;

#[derive(Debug, Clone)]
pub struct Sealed {
    pub bytes: Vec<u8>,
    /// Passphrase (base64url, 43 characters).
    pub key: String,
    /// SHA-256 of `bytes`, lowercase hex.
    pub sha256: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The file is not the one described by the command.
    HashMismatch,
    /// Not a sealed file, or wrong key.
    Undecryptable,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::HashMismatch => "the file does not match the review (hash differs)",
            Self::Undecryptable => "the file cannot be decrypted (wrong key?)",
        })
    }
}

impl std::error::Error for OpenError {}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("system random source");
    out
}

/// A new random passphrase.
pub fn new_key() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random::<32>())
}

fn key_iv(key: &str, salt: &[u8]) -> ([u8; 32], [u8; 16]) {
    let mut out = [0u8; 48];
    pbkdf2::pbkdf2_hmac::<Sha256>(key.as_bytes(), salt, ITERATIONS, &mut out);
    let (k, iv) = out.split_at(32);
    (k.try_into().unwrap(), iv.try_into().unwrap())
}

/// Encrypts like `openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256`.
pub fn encrypt(plain: &[u8], key: &str) -> Vec<u8> {
    encrypt_with_salt(plain, key, random::<8>())
}

fn encrypt_with_salt(plain: &[u8], key: &str, salt: [u8; 8]) -> Vec<u8> {
    let (k, iv) = key_iv(key, &salt);
    let cipher = Enc::new(&k.into(), &iv.into()).encrypt_padded_vec::<Pkcs7>(plain);
    [MAGIC.as_slice(), &salt, &cipher].concat()
}

/// Reverses [`encrypt`].
pub fn decrypt(sealed: &[u8], key: &str) -> Result<Vec<u8>, OpenError> {
    if sealed.len() < 16 || &sealed[..8] != MAGIC {
        return Err(OpenError::Undecryptable);
    }
    let (k, iv) = key_iv(key, &sealed[8..16]);
    Dec::new(&k.into(), &iv.into())
        .decrypt_padded_vec::<Pkcs7>(&sealed[16..])
        .map_err(|_| OpenError::Undecryptable)
}

/// `tar.gz` of the review folder, entries under `<id>/`.
pub fn pack(dir: &Path, id: &str) -> io::Result<Vec<u8>> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(gz);
    tar.follow_symlinks(false);
    for name in SENT {
        let path = dir.join(name);
        if path.is_dir() {
            tar.append_dir_all(format!("{id}/{name}"), &path)?;
        } else if path.is_file() {
            tar.append_path_with_name(&path, format!("{id}/{name}"))?;
        }
    }
    tar.into_inner()?.finish()
}

/// Unpacks a `tar.gz` made by [`pack`] into `dest`: regular files and
/// folders only, refusing absolute paths and `..`.
pub fn unpack(tar_gz: &[u8], dest: &Path) -> io::Result<()> {
    use std::path::Component;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tar_gz));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsafe path in review: {}", path.display()),
            ));
        }
        let target = dest.join(&path);
        match entry.header().entry_type() {
            tar::EntryType::Directory => std::fs::create_dir_all(&target)?,
            tar::EntryType::Regular => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut file = std::fs::File::create(&target)?;
                io::copy(&mut entry, &mut file)?;
            }
            _ => {} // Links and others are never written by `pack`.
        }
    }
    Ok(())
}

/// Packs and encrypts a review folder with a new key.
pub fn seal_dir(dir: &Path, id: &str) -> io::Result<Sealed> {
    let key = new_key();
    let bytes = encrypt(&pack(dir, id)?, &key);
    let sha256 = sha256_hex(&bytes);
    Ok(Sealed { bytes, key, sha256 })
}

/// Checks the hash, decrypts and returns the `tar.gz`.
pub fn open(sealed: &[u8], key: &str, sha256: &str) -> Result<Vec<u8>, OpenError> {
    if !sha256_hex(sealed).eq_ignore_ascii_case(sha256) {
        return Err(OpenError::HashMismatch);
    }
    decrypt(sealed, key)
}

/// First line of a `.vibereview` export (SPEC EXP-07).
const EXPORT_MAGIC: &str = "vibereview1";

/// A `.vibereview` file: `vibereview1 <key> <sha256>\n` then the sealed bytes.
/// The key travels with the file: an export is meant to be shared as is
/// (a tester sending a review to a developer), the encryption only keeps the
/// carrier (mail, chat) from previewing it.
pub fn export_file(sealed: &Sealed) -> Vec<u8> {
    let mut out = format!("{EXPORT_MAGIC} {} {}\n", sealed.key, sealed.sha256).into_bytes();
    out.extend_from_slice(&sealed.bytes);
    out
}

/// Checks and opens a `.vibereview` file; returns the `tar.gz`.
pub fn open_export(file: &[u8]) -> Result<Vec<u8>, OpenError> {
    let end = file
        .iter()
        .take(256)
        .position(|&b| b == b'\n')
        .ok_or(OpenError::Undecryptable)?;
    let head = std::str::from_utf8(&file[..end]).map_err(|_| OpenError::Undecryptable)?;
    let mut parts = head.split(' ');
    let (Some(EXPORT_MAGIC), Some(key), Some(sum), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(OpenError::Undecryptable);
    };
    open(&file[end + 1..], key, sum)
}

/// Name of the review folder inside a `tar.gz` made by [`pack`].
pub fn packed_id(tar_gz: &[u8]) -> io::Result<String> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tar_gz));
    let first = archive
        .entries()?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty review"))??;
    let path = first.path()?.into_owned();
    match path.components().next() {
        Some(std::path::Component::Normal(id)) => Ok(id.to_string_lossy().into_owned()),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad review archive",
        )),
    }
}

/// Reads a whole file.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    std::fs::File::open(path)?.read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vr-seal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample_review(dir: &Path) {
        std::fs::create_dir_all(dir.join("captures")).unwrap();
        std::fs::write(
            dir.join("review.md"),
            "# Vibe Review\n\nhello [capture_01]\n",
        )
        .unwrap();
        std::fs::write(dir.join("meta.json"), "{}").unwrap();
        std::fs::write(dir.join("captures/capture_01.png"), [1u8, 2, 3]).unwrap();
        std::fs::write(dir.join("audio.wav"), [9u8; 100]).unwrap();
    }

    #[test]
    fn known_openssl_vector() {
        // printf 'hello vibe review' | openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256
        //   -S 0102030405060708 -pass pass:secret | xxd -p   (no header with -S)
        let sealed = encrypt_with_salt(b"hello vibe review", "secret", [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(&sealed[..16], b"Salted__\x01\x02\x03\x04\x05\x06\x07\x08");
        assert_eq!(
            sealed[16..],
            [
                0x26, 0xa0, 0xb0, 0x1c, 0xa9, 0xaa, 0x5a, 0x7d, 0xdb, 0x52, 0x93, 0xc4, 0xfc, 0x69,
                0xb0, 0x77, 0x6b, 0x29, 0xdd, 0x49, 0x77, 0x6a, 0x31, 0x05, 0xde, 0x3e, 0xe8, 0xe3,
                0x68, 0x89, 0x80, 0xd7,
            ]
        );
        assert_eq!(decrypt(&sealed, "secret").unwrap(), b"hello vibe review");
    }

    #[test]
    fn wrong_key_or_changed_file_is_refused() {
        let key = new_key();
        let sealed = encrypt(b"some review", &key);
        let hash = sha256_hex(&sealed);
        assert_eq!(open(&sealed, &key, &hash).unwrap(), b"some review");
        // A wrong key fails, or (rarely, padding by chance) gives garbage.
        assert_ne!(
            open(&sealed, &new_key(), &hash).ok(),
            Some(b"some review".to_vec())
        );
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(open(&changed, &key, &hash), Err(OpenError::HashMismatch));
        assert_eq!(
            decrypt(b"not sealed at all", &key),
            Err(OpenError::Undecryptable)
        );
    }

    #[test]
    fn review_round_trip_without_audio() {
        let src = temp_dir("src");
        sample_review(&src);
        let sealed = seal_dir(&src, "2026-12-16T10-00-00_abcd").unwrap();
        assert_eq!(sealed.key.len(), 43);
        let tar_gz = open(&sealed.bytes, &sealed.key, &sealed.sha256).unwrap();
        let dest = temp_dir("dest");
        unpack(&tar_gz, &dest).unwrap();
        let out = dest.join("2026-12-16T10-00-00_abcd");
        assert_eq!(
            std::fs::read_to_string(out.join("review.md")).unwrap(),
            "# Vibe Review\n\nhello [capture_01]\n"
        );
        assert_eq!(
            std::fs::read(out.join("captures/capture_01.png")).unwrap(),
            [1, 2, 3]
        );
        assert!(!out.join("audio.wav").exists(), "audio must stay local");
        let _ = std::fs::remove_dir_all(src);
        let _ = std::fs::remove_dir_all(dest);
    }

    #[test]
    fn unpack_refuses_paths_leaving_the_folder() {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_entry_type(tar::EntryType::Regular);
        // Bypass the builder's own path checks to forge a hostile entry.
        header.as_gnu_mut().unwrap().name[..9].copy_from_slice(b"../evil.t");
        header.set_cksum();
        tar.append(&header, &b"x"[..]).unwrap();
        let tar_gz = tar.into_inner().unwrap().finish().unwrap();
        let dest = temp_dir("evil");
        assert!(unpack(&tar_gz, &dest).is_err());
        assert!(!dest.parent().unwrap().join("evil.t").exists());
        let _ = std::fs::remove_dir_all(dest);
    }

    #[test]
    fn export_round_trip() {
        let src = temp_dir("export");
        sample_review(&src);
        let sealed = seal_dir(&src, "2026-12-16T10-00-00_ef01").unwrap();
        let file = export_file(&sealed);
        assert!(file.starts_with(b"vibereview1 "));
        assert_eq!(file.iter().position(|&b| b == b'\n'), Some(120));
        let tar_gz = open_export(&file).unwrap();
        assert_eq!(packed_id(&tar_gz).unwrap(), "2026-12-16T10-00-00_ef01");
        let mut changed = file.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(open_export(&changed), Err(OpenError::HashMismatch));
        assert_eq!(open_export(b"PNG..."), Err(OpenError::Undecryptable));
        let _ = std::fs::remove_dir_all(src);
    }

    /// Interop with the real `openssl` binary (CI Linux; skipped when absent).
    #[test]
    fn stock_openssl_can_open_it() {
        let dir = temp_dir("openssl");
        let key = new_key();
        let file = dir.join("review.vr");
        std::fs::write(&file, encrypt(b"opened by openssl", &key)).unwrap();
        let out = std::process::Command::new("openssl")
            .args([
                "enc",
                "-d",
                "-aes-256-cbc",
                "-pbkdf2",
                "-iter",
                "100000",
                "-md",
                "sha256",
            ])
            .arg("-pass")
            .arg(format!("pass:{key}"))
            .arg("-in")
            .arg(&file)
            .output();
        let Ok(out) = out else {
            eprintln!("openssl not found: interop not checked");
            return;
        };
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, b"opened by openssl");
        let _ = std::fs::remove_dir_all(dir);
    }
}
