use crate::error::Result;
use crate::security::atomic_write_bytes;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// All 57 legacy Nitomation config keys + GlassPulse v2.0 Pro keys.
/// Typed struct ensures zero falsy-`or` bugs (0.0 mm kerf, 0 days All-Time, 0 threshold preserved!).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // UI & Appearance
    pub theme: String,              // "light" | "dark"
    pub language: String,           // "hi" (Devanagari) | "en-IN" (Indian English)
    pub sidebar_collapsed: bool,

    // Paths
    pub pdf_vault_dir: String,
    pub modern_wo_dir: String,
    pub working_excel_path: String,
    pub watch_folders: Vec<String>,

    // Printing & Auto-Capture
    pub printer_name: String,
    pub default_print_copies: u32,
    pub capture_enabled: bool,
    pub capture_auto_add: bool,
    pub capture_forward_print: bool,
    pub capture_default_ok: bool,
    pub auto_print_on_stock_ok: bool,
    pub warn_before_print_if_no_stock: bool,

    // Windows startup
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub minimize_to_tray: bool,

    // Glass Cut-Here & Directional Rules
    pub self_cut_exclusions: String,
    pub always_cut_here_keywords: String,
    pub apply_exclusions_to_all_firms: bool,
    pub directional_keywords: String,

    // Modern Dispatch W O Defaults
    pub wo_print_copies: u32,
    pub default_wo_doc_no: i64,
    pub default_vehicle: String,
    pub default_driver: String,
    pub vehicles_list: Vec<String>,
    pub drivers_list: Vec<String>,

    // Operations & Alerts
    pub scan_max_age_days: u32,
    pub scan_min_match_pct: u32,
    pub overdue_hours_threshold: u32,
    pub low_stock_threshold: u32,
    pub inactive_party_days: u32,

    // 2D Guillotine Optimizer Defaults
    pub opt_kerf_mm: f64,
    pub opt_trim_mm: f64,
    pub opt_polish_margin_mm: f64,
    pub opt_effort_mode: String,     // "fast" | "balanced" | "max_yield"
    pub opt_cut_stage_mode: String,  // "2_stage" | "3_stage"
    pub min_offcut_mm: f64,
    pub remnant_default_rack: String,

    // Billing Defaults (GlassPulse v2)
    pub shop_name: String,
    pub shop_phone: String,
    pub shop_gstin: String,
    pub shop_address: String,
    pub billing_slab_inch: f64,
    pub min_billable_sqft: f64,
    pub default_gst_pct: f64,
    pub default_edgework_rate_rft: f64,
    pub default_bevel_rate_rft: f64,
    pub default_hole_rate: f64,
    pub default_cutout_rate: f64,

    // Security & Backups
    pub pin_lock_enabled: bool,
    pub pin_hash: String,
    pub auto_backup_on_exit: bool,
    pub auto_backup_keep: u32,
    pub last_migration_ts: String,

    // GitHub Auto-Updater (GlassPulse v2)
    pub github_repo: String,
    pub auto_check_updates: bool,

    // Opt-in Legacy Integrations (default OFF for privacy)
    pub integrations_enabled: bool,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub gmail_email: String,
    pub gmail_app_password: String,
    pub gmail_folder: String,
    pub gmail_recipient_filter: String,
    pub gmail_days: u32,
    pub gmail_smart_name_filter: bool,
    pub mobile_sync_enabled: bool,
    pub mobile_wifi_port: u16,
    pub mobile_sync_email: String,
    pub mobile_sync_key: String,
    pub mobile_gdrive_url: String,
    pub mobile_gdrive_interval_min: u32,
    pub mobile_gdrive_local_dir: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let (vault_dir, wo_dir) = default_user_dirs();
        Self {
            theme: "light".into(),
            language: "hi".into(),
            sidebar_collapsed: false,
            pdf_vault_dir: vault_dir,
            modern_wo_dir: wo_dir,
            working_excel_path: String::new(),
            watch_folders: Vec::new(),
            printer_name: String::new(),
            default_print_copies: 1,
            capture_enabled: true,
            capture_auto_add: true,
            capture_forward_print: true,
            capture_default_ok: false,
            auto_print_on_stock_ok: false,
            warn_before_print_if_no_stock: true,
            start_with_windows: false,
            start_minimized: false,
            minimize_to_tray: false,
            self_cut_exclusions: "CLEAR, TINTED, REFLECTIVE, ST 167".into(),
            always_cut_here_keywords: "EXTRA CLEAR, MIRROR, MORU, FLUTE, FLUITE, FLUTED, KASUMI, OPTIMAX, LACQUER, BACKPAINT, FROST, CURVE, ANTIQUE, 4 LINE, 3 LINE".into(),
            apply_exclusions_to_all_firms: false,
            directional_keywords: "MORU,FLUTE,FLUTED,RIBBED,REEDED,LINE,LINED,KASUMI,STRIPED".into(),
            wo_print_copies: 2,
            default_wo_doc_no: 114,
            default_vehicle: "MP09DQ2277".into(),
            default_driver: "LAKHAN".into(),
            vehicles_list: vec![
                "MP09DQ2277".into(),
                "MP09-VEH-2".into(),
                "MP09-VEH-3".into(),
                "MP09-VEH-4".into(),
            ],
            drivers_list: vec![
                "LAKHAN".into(),
                "DAYS SINGH".into(),
                "SURENDRA".into(),
                "RANJIT".into(),
                "SACHIN".into(),
            ],
            scan_max_age_days: 30,
            scan_min_match_pct: 65,
            overdue_hours_threshold: 48,
            low_stock_threshold: 5,
            inactive_party_days: 14,
            opt_kerf_mm: 2.0,
            opt_trim_mm: 10.0,
            opt_polish_margin_mm: 0.0,
            opt_effort_mode: "balanced".into(),
            opt_cut_stage_mode: "3_stage".into(),
            min_offcut_mm: 150.0,
            remnant_default_rack: "Offcut Stand 1".into(),
            shop_name: "GlassPulse Glass Studio".into(),
            shop_phone: String::new(),
            shop_gstin: String::new(),
            shop_address: String::new(),
            billing_slab_inch: 0.0,
            min_billable_sqft: 0.0,
            default_gst_pct: 18.0,
            default_edgework_rate_rft: 0.0,
            default_bevel_rate_rft: 0.0,
            default_hole_rate: 0.0,
            default_cutout_rate: 0.0,
            pin_lock_enabled: false,
            pin_hash: String::new(),
            auto_backup_on_exit: true,
            auto_backup_keep: 15,
            last_migration_ts: String::new(),
            github_repo: "nitinindore99/GlassPulse".into(),
            auto_check_updates: true,
            integrations_enabled: false,
            gemini_api_key: String::new(),
            gemini_model: "gemini-2.5-flash".into(),
            gmail_email: String::new(),
            gmail_app_password: String::new(),
            gmail_folder: "[Gmail]/All Mail".into(),
            gmail_recipient_filter: String::new(),
            gmail_days: 1825,
            gmail_smart_name_filter: true,
            mobile_sync_enabled: false,
            mobile_wifi_port: 8765,
            mobile_sync_email: String::new(),
            mobile_sync_key: String::new(),
            mobile_gdrive_url: String::new(),
            mobile_gdrive_interval_min: 5,
            mobile_gdrive_local_dir: String::new(),
        }
    }
}

/// Platform-safe data directory (fixes Nitomation POSIX `D:\` bug).
pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("GlassPulse");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".glasspulse_data");
    }
    PathBuf::from(".glasspulse_data")
}

fn default_user_dirs() -> (String, String) {
    let base = default_data_dir();
    (
        base.join("pdf_vault").to_string_lossy().into_owned(),
        base.join("modern_wo").to_string_lossy().into_owned(),
    )
}

impl AppConfig {
    pub fn load_or_default(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }
        match fs::read_to_string(path) {
            Ok(txt) => match serde_json::from_str::<AppConfig>(&txt) {
                Ok(cfg) => cfg,
                Err(_) => {
                    // Quarantine corrupt config rather than overwriting silently
                    let ts = Local::now().format("%Y%m%d_%H%M%S");
                    let corrupt = path.with_extension(format!("json.corrupt-{}", ts));
                    let _ = fs::rename(path, corrupt);
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        atomic_write_bytes(path, &json)
    }
}
