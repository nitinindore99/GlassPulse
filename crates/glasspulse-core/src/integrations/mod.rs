use crate::catalog::CLOSED_STAGES;
use crate::db::GlassPulseDb;
use crate::error::{GlassPulseError, Result};
use crate::security::bytes_sha256;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub release_notes: String,
    pub published_at: String,
    pub is_newer: bool,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size_bytes: u64,
}

/// Compare two semver strings like `"2.1.0"` > `"2.0.0"` (tolerates leading `v`).
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .take(3)
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let a = parse(latest);
    let b = parse(current);
    for i in 0..3 {
        let av = *a.get(i).unwrap_or(&0);
        let bv = *b.get(i).unwrap_or(&0);
        if av != bv {
            return av > bv;
        }
    }
    false
}

/// Strictly validate a downloaded portable ZIP update before extracting/applying:
/// - Rejects path traversal (Zip-Slip)
/// - Verifies a genuine `GlassPulse.exe` exists at archive root
/// - Returns SHA-256 of the binary for audit logging.
pub fn validate_update_zip_bytes(zip_bytes: &[u8]) -> Result<String> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| GlassPulseError::Archive(e.to_string()))?;
    let mut found_exe_sha: Option<String> = None;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| GlassPulseError::Archive(e.to_string()))?;
        let name = entry.name().to_string();
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err(GlassPulseError::Validation(format!(
                "Unsafe path in update package (Zip-Slip blocked): {}",
                name
            )));
        }
        if name.eq_ignore_ascii_case("GlassPulse.exe") {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            // PE MZ magic header verification
            if buf.len() < 100_000 || &buf[..2] != b"MZ" {
                return Err(GlassPulseError::Validation(
                    "GlassPulse.exe inside archive is invalid or truncated".into(),
                ));
            }
            found_exe_sha = Some(bytes_sha256(&buf));
        }
    }

    found_exe_sha.ok_or_else(|| {
        GlassPulseError::Validation(
            "Update archive rejected: missing genuine GlassPulse.exe at root".into(),
        )
    })
}

/// Safely extract verified `GlassPulse.exe` from the update ZIP into `dest_exe_path` and return its SHA-256.
pub fn extract_verified_update_exe(zip_bytes: &[u8], dest_exe_path: &std::path::Path) -> Result<String> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| GlassPulseError::Archive(e.to_string()))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| GlassPulseError::Archive(e.to_string()))?;
        let name = entry.name().to_string();
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
            return Err(GlassPulseError::Validation(format!(
                "Unsafe path in update package (Zip-Slip blocked): {}",
                name
            )));
        }
        if name.eq_ignore_ascii_case("GlassPulse.exe") {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            if buf.len() < 100_000 || &buf[..2] != b"MZ" {
                return Err(GlassPulseError::Validation(
                    "GlassPulse.exe inside archive is invalid or truncated".into(),
                ));
            }
            let sha = bytes_sha256(&buf);
            if let Some(parent) = dest_exe_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::security::atomic_write_bytes(dest_exe_path, &buf)?;
            return Ok(sha);
        }
    }

    Err(GlassPulseError::Validation(
        "Update archive rejected: missing genuine GlassPulse.exe at root".into(),
    ))
}

/// Build an opt-in Mobile Live Sync JSON snapshot.
/// FIXES Audit Bug #11: excludes ALL `CLOSED_STAGES` including `SENT TO PLANT`!
pub fn build_mobile_sync_snapshot(db: &GlassPulseDb) -> Result<serde_json::Value> {
    let orders = db.list_orders(false, true)?;
    let open_orders: Vec<_> = orders
        .into_iter()
        .filter(|o| !CLOSED_STAGES.iter().any(|c| c.eq_ignore_ascii_case(&o.stage)))
        .collect();
    let total_open_qty: i64 = open_orders.iter().map(|o| o.qty).sum();
    let total_open_sqft: f64 = open_orders.iter().map(|o| o.sqft).sum();
    let inventory = db.list_inventory()?;
    let kpis = db.dashboard_kpis()?;

    Ok(serde_json::json!({
        "product": "GlassPulse v2.0 Pro",
        "generated_at": chrono::Local::now().to_rfc3339(),
        "open_orders_count": open_orders.len(),
        "total_open_qty": total_open_qty,
        "total_open_sqft": (total_open_sqft * 100.0).round() / 100.0,
        "kpis": kpis,
        "orders": open_orders,
        "inventory": inventory,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("v2.1.0", "2.0.0"));
        assert!(is_newer_version("2.0.1", "2.0.0"));
        assert!(!is_newer_version("2.0.0", "2.0.0"));
        assert!(!is_newer_version("1.9.9", "2.0.0"));
    }

    #[test]
    fn updater_rejects_missing_exe() {
        assert!(validate_update_zip_bytes(b"not a zip").is_err());
    }
}
