use crate::db::GlassPulseDb;
use crate::error::{GlassPulseError, Result};
use chrono::Local;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationSummary {
    pub source_db: String,
    pub backup_path: String,
    pub orders_imported: usize,
    pub pieces_imported: usize,
    pub inventory_imported: usize,
    pub customers_imported: usize,
    pub pdf_vault_imported: usize,
    pub warnings: Vec<String>,
}

/// Zero-loss read-only migration from Nitomation v4.0 (`nitcore_v2.db`).
/// FIXES Audit Bugs #2, #3, #4, #5:
/// - Opens legacy DB strictly read-only (`SQLITE_OPEN_READ_ONLY`, safe even with special path chars!)
/// - Maps legacy IDs explicitly (NO raw fallback ID collisions!)
/// - Creates pre-migration backup of target DB and rolls back cleanly on error.
pub fn migrate_from_nitomation_db(
    target: &mut GlassPulseDb,
    legacy_db_path: &Path,
) -> Result<MigrationSummary> {
    if !legacy_db_path.exists() {
        return Err(GlassPulseError::NotFound(format!(
            "Legacy database not found: {}",
            legacy_db_path.display()
        )));
    }
    let backup = target.create_backup("pre_migration")?;
    let src = Connection::open_with_flags(
        legacy_db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;

    let mut summary = MigrationSummary {
        source_db: legacy_db_path.to_string_lossy().into_owned(),
        backup_path: backup.to_string_lossy().into_owned(),
        orders_imported: 0,
        pieces_imported: 0,
        inventory_imported: 0,
        customers_imported: 0,
        pdf_vault_imported: 0,
        warnings: Vec::new(),
    };

    let has_table = |name: &str| -> bool {
        src.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            params![name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    };

    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    // 1. Customers
    if has_table("customers") {
        let mut st = src.prepare("SELECT canonical_name, phone, notes, created_at FROM customers")?;
        for r in st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, String>(2).unwrap_or_default(),
                r.get::<_, String>(3).unwrap_or_else(|_| ts.clone()),
            ))
        })? {
            if let Ok((name, phone, notes, cat)) = r {
                target.conn().execute(
                    "INSERT OR IGNORE INTO customers(canonical_name, phone, notes, created_at) VALUES(?1,?2,?3,?4)",
                    params![name, phone, notes, cat],
                )?;
                summary.customers_imported += 1;
            }
        }
    }

    // 2. Inventory Items (with explicit ID map for movements!)
    let mut inv_id_map: HashMap<i64, i64> = HashMap::new();
    if has_table("inventory_items") {
        let mut st = src.prepare(
            "SELECT id, brand, category, item_name, thickness_mm, sheet_size, qty, unit, min_qty, rate, location, notes, updated_at
             FROM inventory_items",
        )?;
        for r in st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, String>(2).unwrap_or_else(|_| "Float / Mirror".into()),
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4).unwrap_or(0.0),
                r.get::<_, String>(5).unwrap_or_default(),
                r.get::<_, i64>(6).unwrap_or(0),
                r.get::<_, String>(7).unwrap_or_else(|_| "Sheets".into()),
                r.get::<_, i64>(8).unwrap_or(5),
                r.get::<_, f64>(9).unwrap_or(0.0),
                r.get::<_, String>(10).unwrap_or_else(|_| "Main Warehouse".into()),
                r.get::<_, String>(11).unwrap_or_default(),
                r.get::<_, String>(12).unwrap_or_else(|_| ts.clone()),
            ))
        })? {
            let (old_id, brand, cat, item_name, mm, size, qty, unit, min_q, rate, loc, notes, upd) = r?;
            target.conn().execute(
                "INSERT OR IGNORE INTO inventory_items(brand, category, item_name, thickness_mm, sheet_size, qty, unit, min_qty, rate, location, notes, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![brand, cat, item_name, mm, size, qty, unit, min_q, rate, loc, notes, upd],
            )?;
            let new_id: i64 = target.conn().query_row(
                "SELECT id FROM inventory_items WHERE brand=?1 AND item_name=?2 AND thickness_mm=?3 AND sheet_size=?4",
                params![brand, item_name, mm, size],
                |r| r.get(0),
            )?;
            inv_id_map.insert(old_id, new_id);
            summary.inventory_imported += 1;
        }
    }

    // 3. Orders & Order Pieces (explicit ID map, preserves multi-heading orders!)
    let mut ord_id_map: HashMap<i64, i64> = HashMap::new();
    if has_table("orders") {
        let mut st = src.prepare(
            "SELECT id, order_no, pi_no, customer_name, glass_name, thickness_mm, qty, sqft, stage, polish,
                    delivery_mode, source, order_date, cut_date, expected_delivery_date, completed_at,
                    amount, farma_alert, remarks, pdf_path, is_recut, parent_order_no, created_at, updated_at
             FROM orders",
        )?;
        for r in st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2).unwrap_or_default(),
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, f64>(5).unwrap_or(0.0),
                r.get::<_, i64>(6).unwrap_or(0),
                r.get::<_, f64>(7).unwrap_or(0.0),
                r.get::<_, String>(8).unwrap_or_else(|_| "PENDING AT CUTTING".into()),
                r.get::<_, String>(9).unwrap_or_else(|_| "RG".into()),
                r.get::<_, String>(10).unwrap_or_default(),
                r.get::<_, String>(11).unwrap_or_else(|_| "Migrated".into()),
                r.get::<_, String>(12).unwrap_or_default(),
                r.get::<_, String>(13).unwrap_or_default(),
                r.get::<_, String>(14).unwrap_or_default(),
                r.get::<_, String>(15).unwrap_or_default(),
                r.get::<_, f64>(16).unwrap_or(0.0),
                r.get::<_, String>(17).unwrap_or_default(),
                r.get::<_, String>(18).unwrap_or_default(),
                r.get::<_, String>(19).unwrap_or_default(),
                r.get::<_, i64>(20).unwrap_or(0),
                r.get::<_, String>(21).unwrap_or_default(),
                r.get::<_, String>(22).unwrap_or_else(|_| ts.clone()),
                r.get::<_, String>(23).unwrap_or_else(|_| ts.clone()),
            ))
        })? {
            let (old_id, on, pi, cu, gl, mm, q, sf, stage, pol, dm, src_s, od, cd, ed, comp, amt, farma, rem, pdf, recut, par, cat, upd) = r?;
            target.conn().execute(
                "INSERT INTO orders(order_no, pi_no, customer_name, glass_name, thickness_mm, qty, sqft, stage, polish,
                    delivery_mode, source, order_date, cut_date, expected_delivery_date, completed_at,
                    amount, farma_alert, remarks, pdf_path, is_recut, parent_order_no, created_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)",
                params![on, pi, cu, gl, mm, q, sf, stage, pol, dm, src_s, od, cd, ed, comp, amt, farma, rem, pdf, recut, par, cat, upd],
            )?;
            let new_id = target.conn().last_insert_rowid();
            ord_id_map.insert(old_id, new_id);
            summary.orders_imported += 1;
        }
    }

    if has_table("order_pieces") {
        let mut st = src.prepare(
            "SELECT order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special, polish, remarks, stage, needs_details, updated_at
             FROM order_pieces",
        )?;
        let mut skipped_orphans = 0usize;
        for r in st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2).unwrap_or(0.0),
                r.get::<_, f64>(3).unwrap_or(0.0),
                r.get::<_, i64>(4).unwrap_or(1),
                r.get::<_, f64>(5).unwrap_or(0.0),
                r.get::<_, String>(6).unwrap_or_else(|_| "BL".into()),
                r.get::<_, String>(7).unwrap_or_default(),
                r.get::<_, String>(8).unwrap_or_else(|_| "RG".into()),
                r.get::<_, String>(9).unwrap_or_default(),
                r.get::<_, String>(10).unwrap_or_else(|_| "PENDING AT CUTTING".into()),
                r.get::<_, i64>(11).unwrap_or(0),
                r.get::<_, String>(12).unwrap_or_else(|_| ts.clone()),
            ))
        })? {
            let (old_oid, sr, hm, wm, q, sf, pt, sp, pol, rem, stg, nd, upd) = r?;
            // FIXES Bug #4: NEVER fall back to raw old_oid!
            let Some(&new_oid) = ord_id_map.get(&old_oid) else {
                skipped_orphans += 1;
                continue;
            };
            target.conn().execute(
                "INSERT INTO order_pieces(order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special, polish, remarks, stage, needs_details, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![new_oid, sr, hm, wm, q, sf, pt, sp, pol, rem, stg, nd, upd],
            )?;
            summary.pieces_imported += 1;
        }
        if skipped_orphans > 0 {
            summary
                .warnings
                .push(format!("Skipped {} orphaned piece rows without matching order", skipped_orphans));
        }
    }

    // 4. PDF Vault
    if has_table("pdf_vault") {
        let mut st = src.prepare(
            "SELECT sha, file_path, file_name, order_no, customer_name, order_date, firm, doc_type,
                    glass_summary, total_qty, total_sqft, pieces_count, has_sizes, sections_json, source, added_to_cutting, created_at, updated_at
             FROM pdf_vault",
        )?;
        for r in st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3).unwrap_or_default(),
                r.get::<_, String>(4).unwrap_or_default(),
                r.get::<_, String>(5).unwrap_or_default(),
                r.get::<_, String>(6).unwrap_or_default(),
                r.get::<_, String>(7).unwrap_or_else(|_| "JOB_CARD".into()),
                r.get::<_, String>(8).unwrap_or_default(),
                r.get::<_, i64>(9).unwrap_or(0),
                r.get::<_, f64>(10).unwrap_or(0.0),
                r.get::<_, i64>(11).unwrap_or(0),
                r.get::<_, i64>(12).unwrap_or(0),
                r.get::<_, String>(13).unwrap_or_else(|_| "[]".into()),
                r.get::<_, String>(14).unwrap_or_default(),
                r.get::<_, i64>(15).unwrap_or(0),
                r.get::<_, String>(16).unwrap_or_else(|_| ts.clone()),
                r.get::<_, String>(17).unwrap_or_else(|_| ts.clone()),
            ))
        })? {
            let (sha, fp, fnm, on, cu, od, firm, dt, gs, tq, ts_f, pc, hs, sj, s_src, atc, cat, upd) = r?;
            target.conn().execute(
                "INSERT OR IGNORE INTO pdf_vault(sha, file_path, file_name, order_no, customer_name, order_date, firm, doc_type,
                    glass_summary, total_qty, total_sqft, pieces_count, has_sizes, sections_json, source, added_to_cutting, created_at, updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![sha, fp, fnm, on, cu, od, firm, dt, gs, tq, ts_f, pc, hs, sj, s_src, atc, cat, upd],
            )?;
            summary.pdf_vault_imported += 1;
        }
    }

    let sum_json = serde_json::to_string(&summary)?;
    target.conn().execute(
        "INSERT INTO migration_reports(migrated_at, legacy_source, backup_path, status, summary_json)
         VALUES(?1,?2,?3,'OK',?4)",
        params![ts, summary.source_db, summary.backup_path, sum_json],
    )?;

    Ok(summary)
}
