// Prevents additional console window on Windows in release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use commands::AppState;
use glasspulse_core::automation::ensure_daily_backup;
use glasspulse_core::config::{default_data_dir, AppConfig};
use glasspulse_core::db::GlassPulseDb;
use std::collections::HashSet;
use std::fs;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};

fn main() {
    let data_dir = default_data_dir();
    let _ = fs::create_dir_all(&data_dir);
    let _ = fs::create_dir_all(data_dir.join("print_capture"));
    let _ = fs::create_dir_all(data_dir.join("pdf_vault_backups"));
    let config_path = data_dir.join("glasspulse_config.json");
    let db_path = data_dir.join("glasspulse.db");

    let cfg = AppConfig::load_or_default(&config_path);
    let db = GlassPulseDb::open(&db_path).expect("Failed to open GlassPulse SQLite database");

    // Automatic daily local rolling backup (100% private & offline)
    let _ = ensure_daily_backup(&db, cfg.auto_backup_keep as usize);

    let state = AppState {
        db: Mutex::new(db),
        cfg: Mutex::new(cfg),
        config_path,
        data_dir,
        ignored_capture_shas: Mutex::new(HashSet::new()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .manage(state)
        .setup(|app| {
            // Minimal system tray menu
            let show = MenuItem::with_id(app, "show", "Open GlassPulse", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit GlassPulse", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("GlassPulse v2.0 Pro");
            if let Some(ic) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(ic);
            }
            let _tray = tray_builder
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        if let (Ok(db), Ok(cfg)) = (state.db.lock(), state.cfg.lock()) {
                            if cfg.auto_backup_on_exit {
                                let _ = db.create_backup("auto_exit");
                                let _ = db.prune_backups("auto_exit", cfg.auto_backup_keep as usize);
                            }
                        };
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            // Background Auto Print Capture watch-folder scanner (non-locking, zero driver crashes)
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(10));
                    let st = app_handle.state::<AppState>();
                    let enabled = st
                        .cfg
                        .lock()
                        .map(|c| c.capture_enabled)
                        .unwrap_or(false);
                    if !enabled {
                        continue;
                    }
                    if let Ok(res) = commands::run_auto_capture_pass(&st, None) {
                        if !res.newly_captured.is_empty() {
                            let _ = app_handle.emit("glasspulse://pdf-captured", &res);
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::get_dashboard_kpis,
            commands::list_orders,
            commands::add_order,
            commands::update_order_full,
            commands::update_orders_stage,
            commands::delete_orders,
            commands::log_breakage_and_remake,
            commands::list_breakage_logs,
            commands::list_inventory,
            commands::upsert_inventory_item,
            commands::adjust_inventory,
            commands::list_stock_movements,
            commands::list_racks,
            commands::upsert_rack,
            commands::get_rack_utilization,
            commands::get_low_stock_alerts,
            commands::list_remnants,
            commands::add_remnant,
            commands::set_remnant_status,
            commands::run_2d_optimizer,
            commands::confirm_2d_cut_plan,
            commands::undo_2d_cut_plan,
            commands::list_customers,
            commands::upsert_customer,
            commands::list_rate_cards,
            commands::upsert_rate_card,
            commands::compute_quote_summary,
            commands::list_pdf_vault,
            commands::save_pdf_to_vault,
            commands::parse_pdf_file,
            commands::parse_excel_file,
            commands::import_excel_into_db,
            commands::list_master_glass_names,
            commands::match_glass_name_cmd,
            commands::get_capture_dirs,
            commands::open_path_in_os,
            commands::run_auto_capture_now,
            commands::auto_fill_sizes_from_pdfs,
            commands::next_wo_doc_no,
            commands::list_work_orders,
            commands::create_dispatch_work_order,
            commands::export_orders_csv_cmd,
            commands::export_orders_xlsx_cmd,
            commands::export_inventory_xlsx_cmd,
            commands::export_cut_plan_pdf_cmd,
            commands::generate_qr_sticker_svg,
            commands::quick_command_parse,
            commands::decode_barcode,
            commands::whatsapp_order_text,
            commands::global_search,
            commands::list_notifications,
            commands::mark_notifications_read,
            commands::list_backups,
            commands::create_backup_now,
            commands::restore_backup_file,
            commands::db_integrity_check,
            commands::list_audit_logs,
            commands::migrate_legacy_nitomation_db,
            commands::check_github_update,
            commands::download_and_verify_update,
            commands::get_glass_catalog,
            commands::build_mobile_sync_json,
            commands::get_app_meta,
            commands::scan_local_watch_folder,
            commands::convert_unit_mm_to_suth,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GlassPulse");
}
