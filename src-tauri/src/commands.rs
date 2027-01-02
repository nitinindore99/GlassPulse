use glasspulse_core::automation::{
    backup_pdf_to_vault_dir, parse_barcode, parse_quick_command, scan_watch_folder,
    AutoCaptureResult, BarcodePayload, CapturedPdfItem, DetectedWatchFile, QuickCalcCommand,
};
use glasspulse_core::billing::{
    compute_quote, export_cut_plan_pdf, export_inventory_xlsx, export_orders_csv, export_orders_xlsx,
    export_work_order_pdf, format_whatsapp_order_summary, QuoteLineInput, QuoteSummary,
};
use glasspulse_core::catalog::{
    canonical_stage, default_glass_catalog, match_glass_to_master, mm_to_inch_sut, BillingRule,
    GlassCatalogEntry, MasterGlassMatch, STAGE_DISPATCHED, STAGE_PENDING_CUTTING,
};
use glasspulse_core::config::AppConfig;
use glasspulse_core::db::{
    AuditLogEntry, BackupInfo, BreakageLog, Customer, DashboardKpis, ExcelImportSummary, GlassPulseDb,
    GlobalSearchHit, InventoryItem, NewOrderInput, NewPieceInput, NotificationItem, Order, PartyRateCard,
    PdfVaultItem, Rack, Remnant, StockMovement, UpdateOrderInput, WorkOrder,
};
use glasspulse_core::security::file_sha256;
use glasspulse_core::integrations::{
    build_mobile_sync_snapshot, extract_verified_update_exe, is_newer_version,
    validate_update_zip_bytes, ReleaseInfo,
};
use glasspulse_core::migration::{migrate_from_nitomation_db, MigrationSummary};
use glasspulse_core::optimizer::{
    confirm_cut_plan, optimize_cut_plan, undo_cut_plan, CutPieceRequest, CutPlanResult,
    OptimizerSettings, StockSheetOption,
};
use glasspulse_core::parser::{parse_excel_non_locking, parse_pdf_file_smart, ParsedDocument, ParsedExcelWorkbook};
use glasspulse_core::wms::{compute_low_stock_alerts, compute_rack_utilization, generate_qr_svg, LowStockAlert, RackUtilization};
use glasspulse_core::{PRODUCT_NAME, PRODUCT_VERSION};
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct AppState {
    pub db: Mutex<GlassPulseDb>,
    pub cfg: Mutex<AppConfig>,
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    pub ignored_capture_shas: Mutex<HashSet<String>>,
}

fn map_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize)]
pub struct CaptureDirsInfo {
    pub print_capture_dir: String,
    pub backup_dir: String,
}

#[derive(Serialize)]
pub struct AppMeta {
    pub name: String,
    pub version: String,
    pub data_dir: String,
    pub db_path: String,
}

#[tauri::command]
pub fn get_app_meta(state: State<'_, AppState>) -> Result<AppMeta, String> {
    let db = state.db.lock().map_err(map_err)?;
    Ok(AppMeta {
        name: PRODUCT_NAME.into(),
        version: PRODUCT_VERSION.into(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        db_path: db.path().to_string_lossy().into_owned(),
    })
}

const LOCKED_SHOP_NAME: &str = "GlassPulse Glass Studio";
const LOCKED_GITHUB_REPO: &str = "nitinindore99/GlassPulse";

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    let mut cfg = state.cfg.lock().map_err(map_err)?.clone();
    cfg.shop_name = LOCKED_SHOP_NAME.into();
    cfg.github_repo = LOCKED_GITHUB_REPO.into();
    Ok(cfg)
}

#[tauri::command]
pub fn save_config(state: State<'_, AppState>, mut cfg: AppConfig) -> Result<(), String> {
    cfg.shop_name = LOCKED_SHOP_NAME.into();
    cfg.github_repo = LOCKED_GITHUB_REPO.into();
    cfg.save_atomic(&state.config_path).map_err(map_err)?;
    *state.cfg.lock().map_err(map_err)? = cfg;
    Ok(())
}

#[tauri::command]
pub fn get_glass_catalog() -> Vec<GlassCatalogEntry> {
    default_glass_catalog()
}

#[tauri::command]
pub fn convert_unit_mm_to_suth(mm: f64) -> String {
    mm_to_inch_sut(mm)
}

#[tauri::command]
pub fn get_dashboard_kpis(state: State<'_, AppState>) -> Result<DashboardKpis, String> {
    state.db.lock().map_err(map_err)?.dashboard_kpis().map_err(map_err)
}

#[tauri::command]
pub fn list_orders(
    state: State<'_, AppState>,
    include_closed: bool,
    include_pieces: bool,
) -> Result<Vec<Order>, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .list_orders(include_closed, include_pieces)
        .map_err(map_err)
}

#[tauri::command]
pub fn add_order(state: State<'_, AppState>, input: NewOrderInput) -> Result<i64, String> {
    state.db.lock().map_err(map_err)?.add_order(&input).map_err(map_err)
}

#[tauri::command]
pub fn update_order_full(state: State<'_, AppState>, input: UpdateOrderInput) -> Result<(), String> {
    state.db.lock().map_err(map_err)?.update_order_full(&input).map_err(map_err)
}

#[tauri::command]
pub fn update_orders_stage(
    state: State<'_, AppState>,
    order_ids: Vec<i64>,
    new_stage: String,
    sync_pieces: bool,
    remarks: String,
) -> Result<usize, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .update_orders_stage(&order_ids, &new_stage, sync_pieces, &remarks)
        .map_err(map_err)
}

#[tauri::command]
pub fn delete_orders(state: State<'_, AppState>, order_ids: Vec<i64>) -> Result<usize, String> {
    state.db.lock().map_err(map_err)?.delete_orders(&order_ids).map_err(map_err)
}

#[tauri::command]
pub fn log_breakage_and_remake(
    state: State<'_, AppState>,
    order_id: i64,
    piece_id: Option<i64>,
    width_mm: f64,
    height_mm: f64,
    qty: i64,
    reason: String,
    create_remake_order: bool,
) -> Result<(i64, Option<i64>), String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .log_breakage_and_remake(order_id, piece_id, width_mm, height_mm, qty, &reason, create_remake_order)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_breakage_logs(state: State<'_, AppState>, limit: i64) -> Result<Vec<BreakageLog>, String> {
    state.db.lock().map_err(map_err)?.list_breakage_logs(limit).map_err(map_err)
}

#[tauri::command]
pub fn list_inventory(state: State<'_, AppState>) -> Result<Vec<InventoryItem>, String> {
    state.db.lock().map_err(map_err)?.list_inventory().map_err(map_err)
}

#[tauri::command]
pub fn upsert_inventory_item(state: State<'_, AppState>, item: InventoryItem) -> Result<i64, String> {
    state.db.lock().map_err(map_err)?.upsert_inventory_item(&item).map_err(map_err)
}

#[tauri::command]
pub fn adjust_inventory(
    state: State<'_, AppState>,
    item_id: i64,
    delta: i64,
    reason: String,
    reference: String,
    notes: String,
) -> Result<i64, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .adjust_inventory(item_id, delta, &reason, &reference, &notes)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_stock_movements(state: State<'_, AppState>, limit: i64) -> Result<Vec<StockMovement>, String> {
    state.db.lock().map_err(map_err)?.list_stock_movements(limit).map_err(map_err)
}

#[tauri::command]
pub fn list_racks(state: State<'_, AppState>) -> Result<Vec<Rack>, String> {
    state.db.lock().map_err(map_err)?.list_racks().map_err(map_err)
}

#[tauri::command]
pub fn upsert_rack(state: State<'_, AppState>, rack: Rack) -> Result<i64, String> {
    state.db.lock().map_err(map_err)?.upsert_rack(&rack).map_err(map_err)
}

#[tauri::command]
pub fn get_rack_utilization(state: State<'_, AppState>) -> Result<Vec<RackUtilization>, String> {
    let db = state.db.lock().map_err(map_err)?;
    let racks = db.list_racks().map_err(map_err)?;
    let inv = db.list_inventory().map_err(map_err)?;
    let rems = db.list_remnants(true).map_err(map_err)?;
    Ok(compute_rack_utilization(&racks, &inv, &rems))
}

#[tauri::command]
pub fn get_low_stock_alerts(state: State<'_, AppState>) -> Result<Vec<LowStockAlert>, String> {
    let inv = state.db.lock().map_err(map_err)?.list_inventory().map_err(map_err)?;
    Ok(compute_low_stock_alerts(&inv))
}

#[tauri::command]
pub fn list_remnants(state: State<'_, AppState>, available_only: bool) -> Result<Vec<Remnant>, String> {
    state.db.lock().map_err(map_err)?.list_remnants(available_only).map_err(map_err)
}

#[tauri::command]
pub fn add_remnant(
    state: State<'_, AppState>,
    glass_name: String,
    thickness_mm: f64,
    batch_code: String,
    width_mm: f64,
    height_mm: f64,
    rack_code: String,
    notes: String,
) -> Result<Remnant, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .add_remnant(&glass_name, thickness_mm, &batch_code, width_mm, height_mm, &rack_code, None, &notes)
        .map_err(map_err)
}

#[tauri::command]
pub fn set_remnant_status(state: State<'_, AppState>, id: i64, status: String) -> Result<(), String> {
    state.db.lock().map_err(map_err)?.set_remnant_status(id, &status).map_err(map_err)
}

#[tauri::command]
pub fn run_2d_optimizer(
    state: State<'_, AppState>,
    glass_name: String,
    thickness_mm: f64,
    requests: Vec<CutPieceRequest>,
    stock_sheets: Vec<StockSheetOption>,
    settings: OptimizerSettings,
) -> Result<CutPlanResult, String> {
    let remnants = state.db.lock().map_err(map_err)?.list_remnants(true).map_err(map_err)?;
    optimize_cut_plan(&glass_name, thickness_mm, &requests, &stock_sheets, &remnants, &settings)
        .map_err(map_err)
}

#[tauri::command]
pub fn confirm_2d_cut_plan(
    state: State<'_, AppState>,
    plan: CutPlanResult,
    remnant_rack: String,
) -> Result<i64, String> {
    let mut db = state.db.lock().map_err(map_err)?;
    confirm_cut_plan(&mut db, &plan, &remnant_rack).map_err(map_err)
}

#[tauri::command]
pub fn undo_2d_cut_plan(state: State<'_, AppState>, plan_id: i64) -> Result<(), String> {
    let mut db = state.db.lock().map_err(map_err)?;
    undo_cut_plan(&mut db, plan_id).map_err(map_err)
}

#[tauri::command]
pub fn list_customers(state: State<'_, AppState>) -> Result<Vec<Customer>, String> {
    state.db.lock().map_err(map_err)?.list_customers().map_err(map_err)
}

#[tauri::command]
pub fn upsert_customer(
    state: State<'_, AppState>,
    name: String,
    phone: String,
    gstin: String,
    address: String,
    is_vip: bool,
    notes: String,
) -> Result<i64, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .upsert_customer(&name, &phone, &gstin, &address, is_vip, &notes)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_rate_cards(
    state: State<'_, AppState>,
    customer_name: Option<String>,
) -> Result<Vec<PartyRateCard>, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .list_rate_cards(customer_name.as_deref())
        .map_err(map_err)
}

#[tauri::command]
pub fn upsert_rate_card(
    state: State<'_, AppState>,
    customer_name: String,
    glass_name: String,
    rate_per_sqft: f64,
    edgework_rate_rft: f64,
) -> Result<(), String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .upsert_rate_card(&customer_name, &glass_name, rate_per_sqft, edgework_rate_rft)
        .map_err(map_err)
}

#[tauri::command]
pub fn compute_quote_summary(
    lines: Vec<QuoteLineInput>,
    rule: BillingRule,
    transport_charge: f64,
) -> QuoteSummary {
    compute_quote(&lines, &rule, transport_charge)
}

#[tauri::command]
pub fn list_pdf_vault(state: State<'_, AppState>, query: String, limit: i64) -> Result<Vec<PdfVaultItem>, String> {
    state.db.lock().map_err(map_err)?.list_pdf_vault(&query, limit).map_err(map_err)
}

#[tauri::command]
pub fn parse_pdf_file(
    state: State<'_, AppState>,
    path: String,
    manual_mode: bool,
) -> Result<ParsedDocument, String> {
    let p = PathBuf::from(&path);
    let cfg = state.cfg.lock().map_err(map_err)?.clone();
    let inv = state.db.lock().map_err(map_err)?.list_inventory().map_err(map_err)?;
    parse_pdf_file_smart(
        &p,
        manual_mode,
        &cfg.always_cut_here_keywords,
        &cfg.self_cut_exclusions,
        cfg.apply_exclusions_to_all_firms,
        &inv,
    )
    .map_err(map_err)
}

#[tauri::command]
pub fn parse_excel_file(path: String) -> Result<ParsedExcelWorkbook, String> {
    parse_excel_non_locking(&PathBuf::from(path)).map_err(map_err)
}

#[tauri::command]
pub fn export_orders_csv_cmd(state: State<'_, AppState>, dest: String, include_closed: bool) -> Result<(), String> {
    let orders = state.db.lock().map_err(map_err)?.list_orders(include_closed, false).map_err(map_err)?;
    export_orders_csv(&orders, &PathBuf::from(dest)).map_err(map_err)
}

#[tauri::command]
pub fn export_orders_xlsx_cmd(state: State<'_, AppState>, dest: String, include_closed: bool) -> Result<(), String> {
    let orders = state.db.lock().map_err(map_err)?.list_orders(include_closed, false).map_err(map_err)?;
    export_orders_xlsx(&orders, &PathBuf::from(dest)).map_err(map_err)
}

#[tauri::command]
pub fn export_inventory_xlsx_cmd(state: State<'_, AppState>, dest: String) -> Result<(), String> {
    let inv = state.db.lock().map_err(map_err)?.list_inventory().map_err(map_err)?;
    export_inventory_xlsx(&inv, &PathBuf::from(dest)).map_err(map_err)
}

#[tauri::command]
pub fn export_cut_plan_pdf_cmd(plan: CutPlanResult, dest: String) -> Result<(), String> {
    export_cut_plan_pdf(&plan, &PathBuf::from(dest)).map_err(map_err)
}

#[tauri::command]
pub fn generate_qr_sticker_svg(payload: String, size_px: u32) -> Result<String, String> {
    generate_qr_svg(&payload, size_px).map_err(map_err)
}

#[tauri::command]
pub fn quick_command_parse(raw: String) -> Option<QuickCalcCommand> {
    parse_quick_command(&raw)
}

#[tauri::command]
pub fn decode_barcode(raw: String) -> BarcodePayload {
    parse_barcode(&raw)
}

#[tauri::command]
pub fn whatsapp_order_text(state: State<'_, AppState>, order: Order) -> Result<String, String> {
    let shop = state.cfg.lock().map_err(map_err)?.shop_name.clone();
    Ok(format_whatsapp_order_summary(&order, &shop))
}

#[tauri::command]
pub fn global_search(state: State<'_, AppState>, query: String, limit: i64) -> Result<Vec<GlobalSearchHit>, String> {
    state.db.lock().map_err(map_err)?.global_search(&query, limit).map_err(map_err)
}

#[tauri::command]
pub fn list_notifications(state: State<'_, AppState>, limit: i64) -> Result<Vec<NotificationItem>, String> {
    state.db.lock().map_err(map_err)?.list_notifications(limit).map_err(map_err)
}

#[tauri::command]
pub fn mark_notifications_read(state: State<'_, AppState>) -> Result<(), String> {
    state.db.lock().map_err(map_err)?.mark_all_notifications_read().map_err(map_err)
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    state.db.lock().map_err(map_err)?.list_backups().map_err(map_err)
}

#[tauri::command]
pub fn create_backup_now(state: State<'_, AppState>, tag: String) -> Result<String, String> {
    let p = state.db.lock().map_err(map_err)?.create_backup(&tag).map_err(map_err)?;
    Ok(p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn restore_backup_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .restore_backup(&PathBuf::from(path))
        .map_err(map_err)
}

#[tauri::command]
pub fn db_integrity_check(state: State<'_, AppState>) -> Result<String, String> {
    state.db.lock().map_err(map_err)?.integrity_check().map_err(map_err)
}

#[tauri::command]
pub fn list_audit_logs(state: State<'_, AppState>, limit: i64) -> Result<Vec<AuditLogEntry>, String> {
    state.db.lock().map_err(map_err)?.list_audit_logs(limit).map_err(map_err)
}

#[tauri::command]
pub fn migrate_legacy_nitomation_db(
    state: State<'_, AppState>,
    legacy_db_path: String,
) -> Result<MigrationSummary, String> {
    let mut db = state.db.lock().map_err(map_err)?;
    migrate_from_nitomation_db(&mut db, &PathBuf::from(legacy_db_path)).map_err(map_err)
}

#[tauri::command]
pub fn scan_local_watch_folder(folder: String) -> Result<Vec<DetectedWatchFile>, String> {
    scan_watch_folder(&PathBuf::from(folder)).map_err(map_err)
}

#[tauri::command]
pub fn build_mobile_sync_json(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let db = state.db.lock().map_err(map_err)?;
    build_mobile_sync_snapshot(&db).map_err(map_err)
}

#[tauri::command]
pub async fn check_github_update(_state: State<'_, AppState>) -> Result<ReleaseInfo, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        LOCKED_GITHUB_REPO
    );
    let client = reqwest::Client::builder()
        .user_agent("GlassPulse-Updater/2.0")
        .build()
        .map_err(map_err)?;
    let resp = client.get(&url).send().await.map_err(map_err)?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }
    let val: serde_json::Value = resp.json().await.map_err(map_err)?;
    let tag = val["tag_name"].as_str().unwrap_or("v2.0.0").to_string();
    let notes = val["body"].as_str().unwrap_or("").to_string();
    let published = val["published_at"].as_str().unwrap_or("").to_string();

    let mut asset_name = String::new();
    let mut download_url = String::new();
    let mut asset_size = 0u64;
    if let Some(arr) = val["assets"].as_array() {
        for a in arr {
            let nm = a["name"].as_str().unwrap_or("");
            if nm.eq_ignore_ascii_case("GlassPulse-Portable.zip")
                || nm.eq_ignore_ascii_case("GlassPulse.exe")
            {
                asset_name = nm.to_string();
                download_url = a["browser_download_url"].as_str().unwrap_or("").to_string();
                asset_size = a["size"].as_u64().unwrap_or(0);
                if nm.to_lowercase().ends_with(".zip") {
                    break;
                }
            }
        }
    }

    Ok(ReleaseInfo {
        is_newer: is_newer_version(&tag, PRODUCT_VERSION),
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        tag_name: tag,
        release_notes: notes,
        published_at: published,
        asset_name,
        download_url,
        asset_size_bytes: asset_size,
    })
}

#[tauri::command]
pub async fn download_and_verify_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_url: String,
) -> Result<String, String> {
    if !download_url.starts_with("https://github.com/")
        && !download_url.starts_with("https://objects.githubusercontent.com/")
    {
        return Err("Untrusted download URL rejected".into());
    }

    // Best-effort pre-update safety backup before modifying executable
    if let Ok(db) = state.db.lock() {
        let _ = db.create_backup("pre_update");
    }

    let client = reqwest::Client::builder()
        .user_agent("GlassPulse-Updater/2.0")
        .build()
        .map_err(map_err)?;
    let bytes = client
        .get(&download_url)
        .send()
        .await
        .map_err(map_err)?
        .bytes()
        .await
        .map_err(map_err)?;

    let update_dir = std::env::temp_dir().join("GlassPulse-Update");
    let _ = std::fs::create_dir_all(&update_dir);
    let new_exe = update_dir.join("GlassPulse.exe");

    let sha = if download_url.to_lowercase().ends_with(".exe") {
        if bytes.len() < 100_000 || &bytes[..2] != b"MZ" {
            return Err("Downloaded GlassPulse.exe is invalid or truncated".into());
        }
        glasspulse_core::security::atomic_write_bytes(&new_exe, &bytes).map_err(map_err)?;
        glasspulse_core::security::bytes_sha256(&bytes)
    } else {
        let sha_check = validate_update_zip_bytes(&bytes).map_err(map_err)?;
        let zip_dst = update_dir.join("GlassPulse-Update-Verified.zip");
        std::fs::write(&zip_dst, &bytes).map_err(map_err)?;
        let _ = extract_verified_update_exe(&bytes, &new_exe).map_err(map_err)?;
        sha_check
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;

        let current_exe = std::env::current_exe().map_err(map_err)?;
        let bat_path = std::env::temp_dir().join("glasspulse_apply_update.bat");
        let current_str = current_exe.to_string_lossy();
        let new_str = new_exe.to_string_lossy();
        let bak_str = format!("{}.bak", current_str);
        let dir_str = update_dir.to_string_lossy();

        // Retry loop waits cleanly until the running GlassPulse.exe releases its file lock,
        // backs up the previous executable, swaps in the verified binary, relaunches, and cleans up.
        let script = format!(
            "@echo off\r\n\
setlocal\r\n\
set \"CUR={}\"\r\n\
set \"NEW={}\"\r\n\
set \"BAK={}\"\r\n\
set \"TMPDIR={}\"\r\n\
set /a TRIES=0\r\n\
:waitloop\r\n\
timeout /t 1 /nobreak >nul\r\n\
if exist \"%BAK%\" del /f /q \"%BAK%\" >nul 2>&1\r\n\
move /Y \"%CUR%\" \"%BAK%\" >nul 2>&1\r\n\
if errorlevel 1 (\r\n\
  set /a TRIES+=1\r\n\
  if %TRIES% LSS 20 goto waitloop\r\n\
  goto done\r\n\
)\r\n\
copy /Y \"%NEW%\" \"%CUR%\" >nul 2>&1\r\n\
if errorlevel 1 (\r\n\
  move /Y \"%BAK%\" \"%CUR%\" >nul 2>&1\r\n\
  goto done\r\n\
)\r\n\
start \"\" \"%CUR%\"\r\n\
:done\r\n\
rmdir /s /q \"%TMPDIR%\" >nul 2>&1\r\n\
(goto) 2>nul & del \"%~f0\"\r\n",
            current_str, new_str, bak_str, dir_str
        );
        std::fs::write(&bat_path, script.as_bytes()).map_err(map_err)?;

        std::process::Command::new("cmd")
            .args(["/C", &bat_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .spawn()
            .map_err(map_err)?;

        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(650));
            handle.exit(0);
        });

        return Ok(format!(
            "Update verified (SHA-256: {}). GlassPulse is closing to auto-install and restart...",
            &sha[..16]
        ));
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok(format!(
            "Verified genuine GlassPulse.exe (SHA-256: {}) extracted to {}",
            &sha[..16],
            new_exe.display()
        ))
    }
}

#[tauri::command]
pub fn save_pdf_to_vault(
    state: State<'_, AppState>,
    file_path: String,
    doc: ParsedDocument,
    source: String,
    added_to_cutting: bool,
) -> Result<i64, String> {
    let p = PathBuf::from(&file_path);
    let sha = file_sha256(&p).map_err(map_err)?;
    let fname = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("order.pdf")
        .to_string();
    let backup_root = state.data_dir.join("pdf_vault_backups");
    let stored_path = backup_pdf_to_vault_dir(&p, &backup_root, &doc.order_no, &doc.customer_name, &sha)
        .map(|bp| bp.to_string_lossy().into_owned())
        .unwrap_or_else(|_| file_path.clone());
    let pieces_count: i64 = doc.sections.iter().map(|s| s.pieces.len() as i64).sum();
    let has_sizes = pieces_count > 0;
    let sections_json = serde_json::to_string(&doc.sections).map_err(map_err)?;
    state
        .db
        .lock()
        .map_err(map_err)?
        .upsert_pdf_vault(
            &sha,
            &stored_path,
            &fname,
            &doc.order_no,
            &doc.customer_name,
            &doc.order_date,
            &doc.firm,
            &doc.doc_type,
            &doc.glass_summary,
            doc.total_qty as i64,
            doc.total_sqft,
            pieces_count,
            has_sizes,
            &sections_json,
            &source,
            added_to_cutting,
        )
        .map_err(map_err)
}

#[tauri::command]
pub fn import_excel_into_db(
    state: State<'_, AppState>,
    path: String,
) -> Result<ExcelImportSummary, String> {
    let wb = parse_excel_non_locking(&PathBuf::from(&path)).map_err(map_err)?;
    let mut db = state.db.lock().map_err(map_err)?;
    let mut orders_added = 0usize;
    let mut orders_skipped_dup = 0usize;
    let mut stock_upserted = 0usize;

    for row in &wb.orders {
        if db
            .find_order_duplicate(&row.order_no, &row.customer_name, &row.glass_name)
            .map_err(map_err)?
            .is_some()
        {
            orders_skipped_dup += 1;
            continue;
        }
        let stage = canonical_stage(&row.status)
            .unwrap_or(STAGE_PENDING_CUTTING)
            .to_string();
        let mm = glasspulse_core::catalog::extract_thickness_mm(&row.glass_name);
        db.add_order(&NewOrderInput {
            order_no: row.order_no.clone(),
            pi_no: String::new(),
            customer_name: row.customer_name.clone(),
            glass_name: row.glass_name.clone(),
            thickness_mm: mm,
            qty: row.qty,
            sqft: row.sqft,
            stage,
            priority: "NORMAL".into(),
            polish: if mm > 5.0 { "CEP".into() } else { "RG".into() },
            source: format!("Excel: {}", wb.file_name),
            order_date: row.order_date.clone(),
            farma_alert: String::new(),
            remarks: row.remarks.clone(),
            pdf_path: path.clone(),
            is_recut: false,
            parent_order_no: String::new(),
            pieces: Vec::new(),
        })
        .map_err(map_err)?;
        orders_added += 1;
    }

    for st in &wb.stock {
        let _ = db
            .upsert_inventory_item(&InventoryItem {
                id: 0,
                brand: st.brand.clone(),
                category: "Float / Mirror".into(),
                item_name: st.item_name.clone(),
                thickness_mm: st.thickness_mm,
                sheet_size: st.sheet_size.clone(),
                qty: st.qty,
                unit: "Sheets".into(),
                min_qty: 5,
                rate: st.rate,
                location: "Main Warehouse".into(),
                rack_code: String::new(),
                notes: format!("Imported from {}", wb.file_name),
                total_sqft: 0.0,
                updated_at: String::new(),
            })
            .map_err(map_err)?;
        stock_upserted += 1;
    }

    Ok(ExcelImportSummary {
        file_name: wb.file_name,
        orders_added,
        orders_skipped_dup,
        stock_upserted,
        warnings: wb.warnings,
    })
}

#[tauri::command]
pub fn next_wo_doc_no(state: State<'_, AppState>) -> Result<String, String> {
    let start = state.cfg.lock().map_err(map_err)?.default_wo_doc_no;
    state
        .db
        .lock()
        .map_err(map_err)?
        .reserve_wo_doc_no(start)
        .map_err(map_err)
}

#[tauri::command]
pub fn list_work_orders(state: State<'_, AppState>, limit: i64) -> Result<Vec<WorkOrder>, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .list_work_orders(limit)
        .map_err(map_err)
}

#[tauri::command]
pub fn create_dispatch_work_order(
    state: State<'_, AppState>,
    order_ids: Vec<i64>,
    vehicle: String,
    driver: String,
    doc_no: String,
    dest_pdf_path: String,
    mark_dispatched: bool,
) -> Result<i64, String> {
    let mut db = state.db.lock().map_err(map_err)?;
    let all_orders = db.list_orders(true, false).map_err(map_err)?;
    let selected: Vec<Order> = all_orders
        .into_iter()
        .filter(|o| order_ids.contains(&o.id))
        .collect();
    if selected.is_empty() {
        return Err("Select at least one order for Work Order".into());
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    export_work_order_pdf(
        &doc_no,
        &today,
        &vehicle,
        &driver,
        &selected,
        &PathBuf::from(&dest_pdf_path),
    )
    .map_err(map_err)?;
    let going_pcs: i64 = selected.iter().map(|o| o.qty).sum();
    let wo_id = db
        .insert_work_order(&doc_no, &vehicle, &driver, going_pcs, 0, &dest_pdf_path)
        .map_err(map_err)?;
    if mark_dispatched {
        db.update_orders_stage(
            &order_ids,
            STAGE_DISPATCHED,
            true,
            &format!("Dispatched via W O #{} ({})", doc_no, vehicle),
        )
        .map_err(map_err)?;
    }
    Ok(wo_id)
}

#[tauri::command]
pub fn list_master_glass_names(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state
        .db
        .lock()
        .map_err(map_err)?
        .list_master_glass_names()
        .map_err(map_err)
}

#[tauri::command]
pub fn match_glass_name_cmd(
    state: State<'_, AppState>,
    raw_name: String,
    thickness_mm: f64,
) -> Result<MasterGlassMatch, String> {
    let masters = state
        .db
        .lock()
        .map_err(map_err)?
        .list_master_glass_names()
        .map_err(map_err)?;
    Ok(match_glass_to_master(&raw_name, thickness_mm, &masters))
}

#[tauri::command]
pub fn get_capture_dirs(state: State<'_, AppState>) -> Result<CaptureDirsInfo, String> {
    let print_capture = state.data_dir.join("print_capture");
    let backup_dir = state.data_dir.join("pdf_vault_backups");
    let _ = std::fs::create_dir_all(&print_capture);
    let _ = std::fs::create_dir_all(&backup_dir);
    Ok(CaptureDirsInfo {
        print_capture_dir: print_capture.to_string_lossy().into_owned(),
        backup_dir: backup_dir.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn open_path_in_os(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("Path does not exist: {}", path));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&p)
            .spawn()
            .map_err(map_err)?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&p)
            .spawn()
            .map_err(map_err)?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&p)
            .spawn()
            .map_err(map_err)?;
    }
    Ok(())
}

/// Core non-locking auto-capture pass shared by the background watcher thread and manual Scan Now button.
/// Scans `<data_dir>/print_capture` + every folder in `cfg.watch_folders`, filters out commercial PIs /
/// app-generated slips, stores a permanent dated backup copy under `<data_dir>/pdf_vault_backups/YYYY-MM/`,
/// indexes into `pdf_vault`, and optionally auto-feeds default-eligible glass sections to Pending Cutting.
pub fn run_auto_capture_pass(
    state: &AppState,
    auto_feed_override: Option<bool>,
) -> Result<AutoCaptureResult, String> {
    let cfg = state.cfg.lock().map_err(map_err)?.clone();
    let print_capture = state.data_dir.join("print_capture");
    let backup_root = state.data_dir.join("pdf_vault_backups");
    let _ = std::fs::create_dir_all(&print_capture);
    let _ = std::fs::create_dir_all(&backup_root);

    let mut folders: Vec<PathBuf> = vec![print_capture];
    for f in &cfg.watch_folders {
        let t = f.trim();
        if !t.is_empty() {
            let pb = PathBuf::from(t);
            if !folders.iter().any(|x| x == &pb) {
                folders.push(pb);
            }
        }
    }

    let auto_feed = auto_feed_override.unwrap_or(cfg.capture_auto_add);
    let inv = state.db.lock().map_err(map_err)?.list_inventory().map_err(map_err)?;
    let masters = state
        .db
        .lock()
        .map_err(map_err)?
        .list_master_glass_names()
        .map_err(map_err)?;

    let mut res = AutoCaptureResult {
        scanned_files: 0,
        newly_captured: Vec::new(),
        skipped_existing: 0,
        skipped_blocked: 0,
        errors: Vec::new(),
    };

    for folder in folders {
        let files = match scan_watch_folder(&folder) {
            Ok(v) => v,
            Err(e) => {
                res.errors.push(format!("{}: {}", folder.display(), e));
                continue;
            }
        };
        for f in files {
            if f.kind != "PDF" {
                continue;
            }
            res.scanned_files += 1;

            // Fast skip if already ignored or already indexed in pdf_vault
            let ignored = state
                .ignored_capture_shas
                .lock()
                .map_err(map_err)?
                .contains(&f.sha256);
            if ignored {
                res.skipped_existing += 1;
                continue;
            }
            let exists = state
                .db
                .lock()
                .map_err(map_err)?
                .has_pdf_vault_sha(&f.sha256)
                .map_err(map_err)?;
            if exists {
                res.skipped_existing += 1;
                continue;
            }

            let src_path = PathBuf::from(&f.path);
            let doc = match parse_pdf_file_smart(
                &src_path,
                false,
                &cfg.always_cut_here_keywords,
                &cfg.self_cut_exclusions,
                cfg.apply_exclusions_to_all_firms,
                &inv,
            ) {
                Ok(d) => d,
                Err(e) => {
                    res.errors.push(format!("{}: {}", f.file_name, e));
                    continue;
                }
            };

            if doc.sections.is_empty()
                || matches!(
                    doc.doc_type.as_str(),
                    "BLOCKED_PI" | "APP_GENERATED" | "IMAGE_PDF"
                )
            {
                if let Ok(mut set) = state.ignored_capture_shas.lock() {
                    set.insert(f.sha256.clone());
                }
                res.skipped_blocked += 1;
                continue;
            }

            // Copy permanent backup PDF into `<data_dir>/pdf_vault_backups/YYYY-MM/`
            let backup_path = match backup_pdf_to_vault_dir(
                &src_path,
                &backup_root,
                &doc.order_no,
                &doc.customer_name,
                &f.sha256,
            ) {
                Ok(bp) => bp.to_string_lossy().into_owned(),
                Err(e) => {
                    res.errors.push(format!("Backup {}: {}", f.file_name, e));
                    f.path.clone()
                }
            };

            let pieces_count: i64 = doc.sections.iter().map(|s| s.pieces.len() as i64).sum();
            let sections_json = serde_json::to_string(&doc.sections).map_err(map_err)?;

            let mut added_any = false;
            {
                let mut db = state.db.lock().map_err(map_err)?;
                if auto_feed {
                    for sec in &doc.sections {
                        if !sec.cut_here_default {
                            continue;
                        }
                        let matched = match_glass_to_master(&sec.glass_name, sec.thickness_mm, &masters);
                        let glass_label = matched
                            .matched_name
                            .unwrap_or_else(|| {
                                if !sec.normalized_label.is_empty() {
                                    sec.normalized_label.clone()
                                } else {
                                    sec.glass_name.clone()
                                }
                            });
                        let ord_no = if doc.order_no.is_empty() {
                            format!("CAP-{}", &f.sha256[..6].to_uppercase())
                        } else {
                            doc.order_no.clone()
                        };
                        let cust = if doc.customer_name.is_empty() {
                            "Auto-Captured Party".into()
                        } else {
                            doc.customer_name.clone()
                        };
                        if db
                            .find_order_duplicate(&ord_no, &cust, &glass_label)
                            .map_err(map_err)?
                            .is_some()
                        {
                            continue;
                        }
                        let pieces: Vec<NewPieceInput> = sec
                            .pieces
                            .iter()
                            .map(|p| NewPieceInput {
                                sr: p.sr.clone(),
                                height_mm: p.height_mm,
                                width_mm: p.width_mm,
                                qty: p.qty as i64,
                                sqft: p.sqft,
                                piece_type: "BL".into(),
                                special: String::new(),
                                polish: if p.polish.is_empty() {
                                    sec.polish.clone()
                                } else {
                                    p.polish.clone()
                                },
                                bevel_mm: 0.0,
                                holes: p.holes as i64,
                                cutouts: p.cutouts as i64,
                                frosting: false,
                                toughening: false,
                                remarks: p.remarks.clone(),
                                needs_details: false,
                            })
                            .collect();
                        let _ = db
                            .add_order(&NewOrderInput {
                                order_no: ord_no,
                                pi_no: String::new(),
                                customer_name: cust,
                                glass_name: glass_label,
                                thickness_mm: sec.thickness_mm,
                                qty: sec.total_qty as i64,
                                sqft: sec.total_sqft,
                                stage: STAGE_PENDING_CUTTING.into(),
                                priority: "NORMAL".into(),
                                polish: sec.polish.clone(),
                                source: "Auto Print Capture".into(),
                                order_date: doc.order_date.clone(),
                                farma_alert: sec.farma_alert.clone(),
                                remarks: sec.cut_here_reason.clone(),
                                pdf_path: backup_path.clone(),
                                is_recut: false,
                                parent_order_no: String::new(),
                                pieces,
                            })
                            .map_err(map_err)?;
                        added_any = true;
                    }
                }

                db.upsert_pdf_vault(
                    &f.sha256,
                    &backup_path,
                    &f.file_name,
                    &doc.order_no,
                    &doc.customer_name,
                    &doc.order_date,
                    &doc.firm,
                    &doc.doc_type,
                    &doc.glass_summary,
                    doc.total_qty as i64,
                    doc.total_sqft,
                    pieces_count,
                    pieces_count > 0,
                    &sections_json,
                    "Auto Print Capture",
                    added_any,
                )
                .map_err(map_err)?;

                let _ = db.insert_notification(
                    "INFO",
                    &format!("PDF Captured: {}", if doc.order_no.is_empty() { &f.file_name } else { &doc.order_no }),
                    &format!(
                        "{} · {} pcs / {:.2} sq.ft{}",
                        doc.customer_name,
                        doc.total_qty,
                        doc.total_sqft,
                        if added_any { " (Auto-fed to Cutting)" } else { " (Ready for Review)" }
                    ),
                );
            }

            res.newly_captured.push(CapturedPdfItem {
                file_name: f.file_name,
                backup_path,
                order_no: doc.order_no,
                customer_name: doc.customer_name,
                total_qty: doc.total_qty,
                total_sqft: doc.total_sqft,
                added_to_cutting: added_any,
            });
        }
    }

    Ok(res)
}

#[tauri::command]
pub fn run_auto_capture_now(
    state: State<'_, AppState>,
    auto_feed_override: Option<bool>,
) -> Result<AutoCaptureResult, String> {
    run_auto_capture_pass(&state, auto_feed_override)
}
