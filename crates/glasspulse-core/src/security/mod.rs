use crate::error::{GlassPulseError, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

type HmacSha256 = Hmac<Sha256>;

const DEFAULT_PBKDF2_ITERS: u32 = 200_000;
const MAX_PBKDF2_ITERS: u32 = 600_000;
const LEGACY_NITCORE_SALT: &[u8] = b"NITCore_v2_Salt";
const LEGACY_NITCORE_ITERS: u32 = 120_000;

/// Hash a workspace PIN using PBKDF2-HMAC-SHA256 with a random 16-byte salt.
pub fn hash_pin(pin: &str) -> Result<String> {
    let pin = pin.trim();
    if pin.len() < 4 {
        return Err(GlassPulseError::Validation(
            "PIN must be at least 4 characters".into(),
        ));
    }
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(pin.as_bytes(), &salt, DEFAULT_PBKDF2_ITERS, &mut out);
    Ok(format!(
        "pbkdf2${}${}${}",
        DEFAULT_PBKDF2_ITERS,
        hex::encode(salt),
        hex::encode(out)
    ))
}

/// Constant-time byte comparison to prevent timing side channels.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Verify a workspace PIN against a stored hash.
/// FAIL-CLOSED: empty/blank `stored_hash` always returns `false` (fixes Nitomation bug).
/// Bounds PBKDF2 iteration count to prevent CPU DoS on tampered configs.
pub fn verify_pin(pin: &str, stored_hash: &str) -> bool {
    let stored = stored_hash.trim();
    if stored.is_empty() {
        return false;
    }
    let pin_bytes = pin.trim().as_bytes();

    if let Some(rest) = stored.strip_prefix("pbkdf2$") {
        let parts: Vec<&str> = rest.split('$').collect();
        if parts.len() != 3 {
            return false;
        }
        let Ok(iters) = parts[0].parse::<u32>() else {
            return false;
        };
        if iters == 0 || iters > MAX_PBKDF2_ITERS {
            return false;
        }
        let (Ok(salt), Ok(expected)) = (hex::decode(parts[1]), hex::decode(parts[2])) else {
            return false;
        };
        if expected.len() != 32 {
            return false;
        }
        let mut actual = [0u8; 32];
        pbkdf2_hmac::<Sha256>(pin_bytes, &salt, iters, &mut actual);
        return constant_time_eq(&actual, &expected);
    }

    // Legacy fixed-salt Nitomation v2/v4 compatibility
    if let Ok(expected) = hex::decode(stored) {
        if expected.len() == 32 {
            let mut actual = [0u8; 32];
            pbkdf2_hmac::<Sha256>(pin_bytes, LEGACY_NITCORE_SALT, LEGACY_NITCORE_ITERS, &mut actual);
            return constant_time_eq(&actual, &expected);
        }
    }

    false
}

/// Generate a strong 256-bit random sync key (hex, 64 chars) — fixes weak 32-bit key bug.
pub fn generate_sync_key() -> String {
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

/// Generate an HMAC-SHA256 hex digest for webhook/sync payloads.
pub fn hmac_sha256_hex(secret: &str, data: &[u8]) -> Result<String> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| GlassPulseError::Auth(e.to_string()))?;
    mac.update(data);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Compute SHA-256 of a file using streaming 1 MiB chunks.
pub fn file_sha256(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Compute SHA-256 of an in-memory byte slice.
pub fn bytes_sha256(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Encode bytes to standard base64 (used for mobile sync setup code).
pub fn base64_encode(data: &[u8]) -> String {
    B64.encode(data)
}

/// Prevent CSV/Excel formula injection (fixes Nitomation export_hub.py bug).
pub fn sanitize_csv_cell(value: &str) -> String {
    let trimmed = value.trim_start();
    if let Some(ch) = trimmed.chars().next() {
        if matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r') {
            return format!("'{}", value);
        }
    }
    value.to_string()
}

/// Atomic file write: writes to a unique sibling temp file, fsyncs, then renames over target.
/// Guarantees zero partial/corrupt files on crash or power cut.
pub fn atomic_write_bytes(target: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let fname = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let tmp_path: PathBuf = parent.join(format!(".{}.tmp-{}", fname, uuid::Uuid::new_v4()));
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

/// Check if an Excel file currently has an active sibling `~$` lock file.
pub fn is_excel_lock_present(xlsx_path: &Path) -> bool {
    let Some(name) = xlsx_path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(parent) = xlsx_path.parent() else {
        return false;
    };
    let lock_name = format!("~${}", name);
    parent.join(lock_name).exists()
}

/// Copy a file to a temporary snapshot for non-locking read access (safe even while open in Excel).
pub fn snapshot_for_read(src: &Path, suffix: &str) -> Result<tempfile::TempPath> {
    let mut tmp = tempfile::Builder::new()
        .prefix("gp_snap_")
        .suffix(suffix)
        .tempfile()?;
    let mut reader = File::open(src)?;
    std::io::copy(&mut reader, tmp.as_file_mut())?;
    tmp.as_file_mut().flush()?;
    Ok(tmp.into_temp_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_hash_and_fail_closed() {
        assert!(!verify_pin("1234", ""));
        assert!(!verify_pin("1234", "   "));
        assert!(!verify_pin("", ""));
        let h = hash_pin("4829").unwrap();
        assert!(verify_pin("4829", &h));
        assert!(!verify_pin("9999", &h));
        // Reject absurd iteration count DoS
        let bad = "pbkdf2$999999999$00000000000000000000000000000000$0000000000000000000000000000000000000000000000000000000000000000";
        assert!(!verify_pin("4829", bad));
    }

    #[test]
    fn legacy_nitcore_pin_compat() {
        let mut expected = [0u8; 32];
        pbkdf2_hmac::<Sha256>(b"1234", LEGACY_NITCORE_SALT, LEGACY_NITCORE_ITERS, &mut expected);
        let hex_h = hex::encode(expected);
        assert!(verify_pin("1234", &hex_h));
        assert!(!verify_pin("4321", &hex_h));
    }

    #[test]
    fn csv_formula_sanitized() {
        assert_eq!(sanitize_csv_cell("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("+919753110099"), "'+919753110099");
        assert_eq!(sanitize_csv_cell("-100"), "'-100");
        assert_eq!(sanitize_csv_cell("@cmd"), "'@cmd");
        assert_eq!(sanitize_csv_cell("6 MM CLEAR"), "6 MM CLEAR");
    }

    #[test]
    fn atomic_write_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("test.json");
        atomic_write_bytes(&p, br#"{"ok":true}"#).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), r#"{"ok":true}"#);
        atomic_write_bytes(&p, br#"{"ok":2}"#).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), r#"{"ok":2}"#);
    }
}
