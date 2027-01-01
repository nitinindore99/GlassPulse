use crate::catalog::{extract_thickness_mm, parse_measurement_to_mm, round2, MM2_TO_SQFT_DIV};
use crate::db::GlassPulseDb;
use crate::error::Result;
use crate::security::file_sha256;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickCalcCommand {
    pub glass_label: String,
    pub thickness_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qty: u32,
    pub sqft_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarcodePayload {
    pub kind: String, // "REMNANT" | "RACK" | "ORDER" | "UNKNOWN"
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedWatchFile {
    pub path: String,
    pub file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub kind: String, // "PDF" | "EXCEL"
}

/// Parse quick-entry universal command box expressions like:
/// `6mm clear 48x36 4` or `5mm gold mirror 1200x600mm 2` or `8mm ec 4x2ft`
pub fn parse_quick_command(raw: &str) -> Option<QuickCalcCommand> {
    let s = raw.trim();
    if s.len() < 6 {
        return None;
    }
    static RE_DIM: OnceLock<Regex> = OnceLock::new();
    let re = RE_DIM.get_or_init(|| {
        Regex::new(r#"(?i)(\d+(?:\.\d+)?)(mm|cm|in|ft|'|"|)\s*[xX×\*]\s*(\d+(?:\.\d+)?)(mm|cm|in|ft|'|"|)(?:\s+(\d{1,4}))?"#).unwrap()
    });
    let cap = re.captures(s)?;
    let d1_s = cap.get(1)?.as_str();
    let u1 = cap.get(2).map(|m| m.as_str()).unwrap_or("");
    let d2_s = cap.get(3)?.as_str();
    let u2 = cap.get(4).map(|m| m.as_str()).unwrap_or("");
    let qty: u32 = cap
        .get(5)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(1)
        .max(1);

    let default_u = if !u2.is_empty() {
        u2
    } else if !u1.is_empty() {
        u1
    } else {
        let a: f64 = d1_s.parse().ok()?;
        let b: f64 = d2_s.parse().ok()?;
        if a > 150.0 || b > 150.0 {
            "mm"
        } else {
            "in"
        }
    };
    let w_mm = parse_measurement_to_mm(&format!("{}{}", d1_s, u1), default_u)?;
    let h_mm = parse_measurement_to_mm(&format!("{}{}", d2_s, u2), default_u)?;
    let prefix = s[..cap.get(0)?.start()].trim();
    let thickness_mm = extract_thickness_mm(prefix);
    let glass_label = if prefix.is_empty() {
        "CLEAR".to_string()
    } else {
        prefix.to_uppercase()
    };
    let sqft_total = round2(((w_mm * h_mm) / MM2_TO_SQFT_DIV) * qty as f64);

    Some(QuickCalcCommand {
        glass_label,
        thickness_mm,
        width_mm: round2(w_mm),
        height_mm: round2(h_mm),
        qty,
        sqft_total,
    })
}

/// Decode QR / USB barcode scanner payloads (`GP|REM|...`, `GP|RACK|...`, `GP|ORD|...`).
pub fn parse_barcode(raw: &str) -> BarcodePayload {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix("GP|") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() >= 2 {
            let kind = match parts[0].to_uppercase().as_str() {
                "REM" | "REMNANT" => "REMNANT",
                "RACK" => "RACK",
                "ORD" | "ORDER" => "ORDER",
                _ => "UNKNOWN",
            };
            return BarcodePayload {
                kind: kind.into(),
                code: parts[1].to_string(),
            };
        }
    }
    BarcodePayload {
        kind: "UNKNOWN".into(),
        code: t.to_string(),
    }
}

/// Non-locking scan of a local watch folder for new PDF or Excel order files.
pub fn scan_watch_folder(folder: &Path) -> Result<Vec<DetectedWatchFile>> {
    if !folder.exists() || !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().into_owned();
        if fname.starts_with("~$") || fname.starts_with('.') {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let kind = match ext.as_str() {
            "pdf" => "PDF",
            "xlsx" | "xlsm" | "xls" => "EXCEL",
            _ => continue,
        };
        let meta = entry.metadata()?;
        if meta.len() == 0 {
            continue;
        }
        if let Ok(sha) = file_sha256(&path) {
            found.push(DetectedWatchFile {
                path: path.to_string_lossy().into_owned(),
                file_name: fname,
                sha256: sha,
                size_bytes: meta.len(),
                kind: kind.into(),
            });
        }
    }
    Ok(found)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturedPdfItem {
    pub file_name: String,
    pub backup_path: String,
    pub order_no: String,
    pub customer_name: String,
    pub total_qty: u32,
    pub total_sqft: f64,
    pub added_to_cutting: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoCaptureResult {
    pub scanned_files: usize,
    pub newly_captured: Vec<CapturedPdfItem>,
    pub skipped_existing: usize,
    pub skipped_blocked: usize,
    pub errors: Vec<String>,
}

fn sanitize_filename_part(s: &str, max_len: usize) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    let collapsed = trimmed
        .split('_')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if collapsed.len() > max_len {
        collapsed[..max_len].trim_end_matches('_').to_string()
    } else {
        collapsed
    }
}

/// Safely copies a PDF into `<backup_root>/YYYY-MM/<order>_<party>_<sha8>.pdf` using a non-locking
/// snapshot + atomic write so the backup copy stays searchable even if the original is deleted.
pub fn backup_pdf_to_vault_dir(
    src_path: &Path,
    backup_root: &Path,
    order_no: &str,
    party: &str,
    sha256: &str,
) -> Result<std::path::PathBuf> {
    let month_dir = backup_root.join(chrono::Local::now().format("%Y-%m").to_string());
    fs::create_dir_all(&month_dir)?;
    let ord_part = {
        let p = sanitize_filename_part(order_no, 24);
        if p.is_empty() { "ORDER".into() } else { p }
    };
    let party_part = {
        let p = sanitize_filename_part(party, 28);
        if p.is_empty() { "PDF".into() } else { p }
    };
    let sha8 = if sha256.len() >= 8 { &sha256[..8] } else { sha256 };
    let dst = month_dir.join(format!("{}_{}_{}.pdf", ord_part, party_part, sha8));
    if !dst.exists() {
        let snap = crate::security::snapshot_for_read(src_path, ".pdf")?;
        let bytes = fs::read(&snap)?;
        crate::security::atomic_write_bytes(&dst, &bytes)?;
    }
    Ok(dst)
}

/// Create daily rolling backup if today's auto backup doesn't exist yet.
pub fn ensure_daily_backup(db: &GlassPulseDb, keep: usize) -> Result<Option<String>> {
    let today_tag = format!("daily_{}", chrono::Local::now().format("%Y%m%d"));
    let existing = db.list_backups()?;
    if existing.iter().any(|b| b.file_name.contains(&today_tag)) {
        return Ok(None);
    }
    let path = db.create_backup(&today_tag)?;
    let _ = db.prune_backups("daily_", keep.max(3));
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_command_and_barcode_parse() {
        let c = parse_quick_command("6mm clear 48x36 4").unwrap();
        assert_eq!(c.thickness_mm, 6.0);
        assert_eq!(c.qty, 4);
        assert!((c.sqft_total - 48.0).abs() < 0.2);

        let b = parse_barcode("GP|REM|REM-260101-ABCDE");
        assert_eq!(b.kind, "REMNANT");
        assert_eq!(b.code, "REM-260101-ABCDE");
    }

    #[test]
    fn backup_pdf_copy_creates_dated_backup() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("orig.pdf");
        std::fs::write(&src, b"%PDF-1.4 sample").unwrap();
        let bkp_root = dir.path().join("vault");
        let dst = backup_pdf_to_vault_dir(&src, &bkp_root, "005896", "ELASA GLASS", "abcdef123456").unwrap();
        assert!(dst.exists());
        assert_eq!(std::fs::read(&dst).unwrap(), b"%PDF-1.4 sample");
        assert!(dst.file_name().unwrap().to_string_lossy().contains("005896_ELASA_GLASS_abcdef12.pdf"));
    }
}
