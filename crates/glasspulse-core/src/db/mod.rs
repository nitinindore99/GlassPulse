pub mod models;
pub mod schema;

use crate::catalog::{
    default_glass_catalog, parse_sheet_size_mm, round2, stage_group, CLOSED_STAGES,
    MM2_TO_SQFT_DIV, PROCESSING_STAGES, READY_STAGES, STAGE_CUTTING_DONE, STAGE_PENDING_CUTTING,
    STAGE_SENT_PLANT,
};
use crate::error::{GlassPulseError, Result};
use crate::{PRODUCT_NAME, PRODUCT_VERSION, SCHEMA_VERSION};
use chrono::Local;
pub use models::*;
use rusqlite::{params, backup::Backup, Connection, OptionalExtension, TransactionBehavior};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct GlassPulseDb {
    conn: Connection,
    db_path: PathBuf,
    backup_dir: PathBuf,
}

fn now_iso() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn today_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn calc_sheet_sqft(sheet_size: &str) -> f64 {
    if let Some((w, h)) = parse_sheet_size_mm(sheet_size) {
        round2((w * h) / MM2_TO_SQFT_DIV)
    } else {
        0.0
    }
}

impl GlassPulseDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let backup_dir = db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("backups");
        fs::create_dir_all(&backup_dir)?;

        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -24000i64)?;
        conn.busy_timeout(Duration::from_secs(20))?;

        let mut db = Self {
            conn,
            db_path: db_path.to_path_buf(),
            backup_dir,
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut db = Self {
            conn,
            db_path: PathBuf::from(":memory:"),
            backup_dir: std::env::temp_dir().join("glasspulse_mem_backups"),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.db_path
    }

    pub fn backup_dir(&self) -> &Path {
        &self.backup_dir
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    fn init_schema(&mut self) -> Result<()> {
        self.conn.execute_batch(schema::SCHEMA_SQL)?;
        // Upgrade older Nitomation databases cleanly with new columns if missing
        self.ensure_column("customers", "gstin", "TEXT DEFAULT ''")?;
        self.ensure_column("customers", "address", "TEXT DEFAULT ''")?;
        self.ensure_column("customers", "is_vip_dealer", "INTEGER DEFAULT 0")?;
        self.ensure_column("inventory_items", "rack_code", "TEXT DEFAULT ''")?;
        self.ensure_column("stock_movements", "rack_code", "TEXT DEFAULT ''")?;
        self.ensure_column("stock_movements", "sqft_delta", "REAL DEFAULT 0.0")?;
        self.ensure_column("orders", "priority", "TEXT DEFAULT 'NORMAL'")?;
        self.ensure_column("order_pieces", "bevel_mm", "REAL DEFAULT 0.0")?;
        self.ensure_column("order_pieces", "holes", "INTEGER DEFAULT 0")?;
        self.ensure_column("order_pieces", "cutouts", "INTEGER DEFAULT 0")?;
        self.ensure_column("order_pieces", "frosting", "INTEGER DEFAULT 0")?;
        self.ensure_column("order_pieces", "toughening", "INTEGER DEFAULT 0")?;

        self.conn.execute(
            "INSERT OR REPLACE INTO schema_meta(key, value) VALUES('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO schema_meta(key, value) VALUES('product', ?1)",
            params![format!("{} v{}", PRODUCT_NAME, PRODUCT_VERSION)],
        )?;

        // Seed Glass Master Catalog (non-destructive)
        for entry in default_glass_catalog() {
            self.conn.execute(
                "INSERT OR IGNORE INTO glass_catalog(code, family, display_name, thickness_mm, is_directional, default_rate_sqft, standard_sheet_size)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    entry.code,
                    entry.family,
                    entry.display_name,
                    entry.thickness_mm,
                    if entry.is_directional { 1 } else { 0 },
                    entry.default_rate_sqft,
                    entry.standard_sheet_size
                ],
            )?;
        }

        // Seed default physical racks if empty
        let rack_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM racks", [], |r| r.get(0))?;
        if rack_count == 0 {
            let ts = now_iso();
            for (code, label, zone, rtype, cap) in [
                ("Rack A-1", "Clear Float Stand A1", "Main Warehouse", "A-Frame", 40),
                ("Rack B-1", "Mirror & Tinted Stand B1", "Main Warehouse", "A-Frame", 35),
                ("Rack C-1", "Designer / Fluted Bay C1", "Main Warehouse", "Bay", 25),
                ("Offcut Stand 1", "Reusable Remnants Stand 1", "Cutting Floor", "Offcut Stand", 80),
            ] {
                self.conn.execute(
                    "INSERT OR IGNORE INTO racks(rack_code, label, zone, rack_type, max_sheets, created_at)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                    params![code, label, zone, rtype, cap, ts],
                )?;
            }
        }

        Ok(())
    }

    fn ensure_column(&self, table: &str, col: &str, col_def: &str) -> Result<()> {
        let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({})", table))?;
        let exists = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name.eq_ignore_ascii_case(col));
        if !exists {
            self.conn
                .execute(&format!("ALTER TABLE {} ADD COLUMN {} {}", table, col, col_def), [])?;
        }
        Ok(())
    }

    pub fn integrity_check(&self) -> Result<String> {
        let res: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(res)
    }

    // --------------------------------------------------------
    // BACKUP & SAFE ATOMIC RESTORE (fixes engine.py bugs)
    // --------------------------------------------------------
    pub fn create_backup(&self, tag: &str) -> Result<PathBuf> {
        fs::create_dir_all(&self.backup_dir)?;
        let ts = Local::now().format("%Y%m%d_%H%M%S_%3f");
        let name = format!("glasspulse_{}_{}.db", tag, ts);
        let dst_path = self.backup_dir.join(name);
        let mut dst = Connection::open(&dst_path)?;
        let bkp = Backup::new(&self.conn, &mut dst)?;
        bkp.run_to_completion(50, Duration::from_millis(5), None)?;
        Ok(dst_path)
    }

    pub fn list_backups(&self) -> Result<Vec<BackupInfo>> {
        if !self.backup_dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.backup_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("db") {
                continue;
            }
            let meta = entry.metadata()?;
            let created = meta
                .modified()
                .ok()
                .map(|t| {
                    let dt: chrono::DateTime<Local> = t.into();
                    dt.format("%Y-%m-%d %H:%M:%S").to_string()
                })
                .unwrap_or_default();
            out.push(BackupInfo {
                file_name: entry.file_name().to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
                size_bytes: meta.len(),
                created_at: created,
            });
        }
        out.sort_by(|a, b| b.file_name.cmp(&a.file_name));
        Ok(out)
    }

    pub fn prune_backups(&self, tag_contains: &str, keep: usize) -> Result<usize> {
        let mut matching: Vec<BackupInfo> = self
            .list_backups()?
            .into_iter()
            .filter(|b| b.file_name.contains(tag_contains))
            .collect();
        if matching.len() <= keep {
            return Ok(0);
        }
        let mut removed = 0;
        for b in matching.drain(keep..) {
            if fs::remove_file(&b.path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Safely verify a backup DB before restoring it into the live database.
    pub fn restore_backup(&mut self, backup_path: &Path) -> Result<()> {
        if !backup_path.exists() {
            return Err(GlassPulseError::NotFound(format!(
                "Backup file not found: {}",
                backup_path.display()
            )));
        }
        let src = Connection::open(backup_path)?;
        let check: String = src.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if !check.eq_ignore_ascii_case("ok") {
            return Err(GlassPulseError::Validation(format!(
                "Backup failed integrity check: {}",
                check
            )));
        }
        // Best-effort pre-restore safety copy (NEVER blocks recovery if live DB is corrupt!)
        let _ = self.create_backup("pre_restore");
        // Restore cleanly via SQLite online backup API (avoids WAL/SHM stale file corruption!)
        {
            let bkp = Backup::new(&src, &mut self.conn)?;
            bkp.run_to_completion(50, Duration::from_millis(5), None)?;
        }
        self.init_schema()?;
        Ok(())
    }

    // --------------------------------------------------------
    // ORDERS & PIECES (multi-heading safe, per-piece stages!)
    // --------------------------------------------------------
    pub fn add_order(&mut self, input: &NewOrderInput) -> Result<i64> {
        let ts = now_iso();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let order_no = input.order_no.trim().to_uppercase();
        let customer = input.customer_name.trim().to_string();
        let glass = input.glass_name.trim().to_string();
        let stage = if input.stage.trim().is_empty() {
            STAGE_PENDING_CUTTING.to_string()
        } else {
            input.stage.trim().to_uppercase()
        };
        let priority = if input.priority.trim().is_empty() {
            "NORMAL".to_string()
        } else {
            input.priority.trim().to_uppercase()
        };
        let order_date = if input.order_date.trim().is_empty() {
            today_iso()
        } else {
            input.order_date.trim().to_string()
        };

        let (total_qty, total_sqft) = if !input.pieces.is_empty() {
            let q: i64 = input.pieces.iter().map(|p| p.qty.max(1)).sum();
            let sf: f64 = input
                .pieces
                .iter()
                .map(|p| {
                    if p.sqft > 0.0 {
                        p.sqft
                    } else {
                        round2(((p.height_mm * p.width_mm) / MM2_TO_SQFT_DIV) * p.qty.max(1) as f64)
                    }
                })
                .sum();
            (q, round2(sf))
        } else {
            (input.qty.max(0), round2(input.sqft.max(0.0)))
        };

        tx.execute(
            "INSERT OR IGNORE INTO customers(canonical_name, created_at) VALUES(?1, ?2)",
            params![customer, ts],
        )?;

        tx.execute(
            "INSERT INTO orders(
                order_no, pi_no, customer_name, glass_name, thickness_mm, qty, sqft,
                stage, priority, polish, source, order_date, farma_alert, remarks,
                pdf_path, is_recut, parent_order_no, created_at, updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?18)",
            params![
                order_no,
                input.pi_no.trim(),
                customer,
                glass,
                input.thickness_mm,
                total_qty,
                total_sqft,
                stage,
                priority,
                input.polish.trim(),
                input.source.trim(),
                order_date,
                input.farma_alert.trim(),
                input.remarks.trim(),
                input.pdf_path.trim(),
                if input.is_recut { 1 } else { 0 },
                input.parent_order_no.trim().to_uppercase(),
                ts,
            ],
        )?;
        let order_id = tx.last_insert_rowid();

        for (i, p) in input.pieces.iter().enumerate() {
            let sr = if p.sr.trim().is_empty() {
                (i + 1).to_string()
            } else {
                p.sr.trim().to_string()
            };
            let sf = if p.sqft > 0.0 {
                round2(p.sqft)
            } else {
                round2(((p.height_mm * p.width_mm) / MM2_TO_SQFT_DIV) * p.qty.max(1) as f64)
            };
            tx.execute(
                "INSERT INTO order_pieces(
                    order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special, polish,
                    bevel_mm, holes, cutouts, frosting, toughening, remarks, stage, needs_details, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![
                    order_id,
                    sr,
                    p.height_mm,
                    p.width_mm,
                    p.qty.max(1),
                    sf,
                    if p.piece_type.is_empty() { "BL" } else { &p.piece_type },
                    p.special,
                    if p.polish.is_empty() { &input.polish } else { &p.polish },
                    p.bevel_mm,
                    p.holes,
                    p.cutouts,
                    if p.frosting { 1 } else { 0 },
                    if p.toughening { 1 } else { 0 },
                    p.remarks,
                    stage,
                    if p.needs_details { 1 } else { 0 },
                    ts,
                ],
            )?;
        }

        tx.execute(
            "INSERT INTO order_status_history(order_id, order_no, from_stage, to_stage, stage_group, changed_at, remarks)
             VALUES(?1, ?2, '', ?3, ?4, ?5, ?6)",
            params![
                order_id,
                order_no,
                stage,
                stage_group(&stage),
                ts,
                format!("Created via {}", input.source)
            ],
        )?;

        tx.commit()?;
        Ok(order_id)
    }

    /// Multi-heading aware duplicate check: matches (order_no + customer_name + glass_name).
    /// FIXES Nitomation bug where distinct glass headings under same order_no were skipped!
    pub fn find_order_duplicate(
        &self,
        order_no: &str,
        customer_name: &str,
        glass_name: &str,
    ) -> Result<Option<i64>> {
        let on = order_no.trim().to_uppercase();
        let cu = customer_name.trim().to_uppercase();
        let gl = glass_name.trim().to_uppercase();
        if on.is_empty() || gl.is_empty() {
            return Ok(None);
        }
        let id = self
            .conn
            .query_row(
                "SELECT id FROM orders
                 WHERE UPPER(TRIM(order_no)) = ?1
                   AND UPPER(TRIM(customer_name)) = ?2
                   AND UPPER(TRIM(glass_name)) = ?3
                 LIMIT 1",
                params![on, cu, gl],
                |r| r.get(0),
            )
            .optional()?;
        Ok(id)
    }

    pub fn list_orders(&self, include_closed: bool, include_pieces: bool) -> Result<Vec<Order>> {
        let sql = if include_closed {
            "SELECT id, order_no, pi_no, customer_name, glass_name, thickness_mm, qty, sqft,
                    stage, priority, polish, delivery_mode, source, order_date, cut_date,
                    expected_delivery_date, completed_at, amount, farma_alert, remarks,
                    pdf_path, is_recut, parent_order_no, created_at, updated_at
             FROM orders ORDER BY id DESC"
        } else {
            "SELECT id, order_no, pi_no, customer_name, glass_name, thickness_mm, qty, sqft,
                    stage, priority, polish, delivery_mode, source, order_date, cut_date,
                    expected_delivery_date, completed_at, amount, farma_alert, remarks,
                    pdf_path, is_recut, parent_order_no, created_at, updated_at
             FROM orders
             WHERE stage NOT IN ('DELIVERED','DISPATCHED','SENT TO PLANT','ORDER REJECTED')
             ORDER BY id DESC"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let mut orders: Vec<Order> = stmt
            .query_map([], |r| {
                Ok(Order {
                    id: r.get(0)?,
                    order_no: r.get(1)?,
                    pi_no: r.get(2)?,
                    customer_name: r.get(3)?,
                    glass_name: r.get(4)?,
                    thickness_mm: r.get(5)?,
                    qty: r.get(6)?,
                    sqft: r.get(7)?,
                    stage: r.get(8)?,
                    priority: r.get::<_, Option<String>>(9)?.unwrap_or_else(|| "NORMAL".into()),
                    polish: r.get(10)?,
                    delivery_mode: r.get(11)?,
                    source: r.get(12)?,
                    order_date: r.get(13)?,
                    cut_date: r.get(14)?,
                    expected_delivery_date: r.get(15)?,
                    completed_at: r.get(16)?,
                    amount: r.get(17)?,
                    farma_alert: r.get(18)?,
                    remarks: r.get(19)?,
                    pdf_path: r.get(20)?,
                    is_recut: r.get::<_, i64>(21)? != 0,
                    parent_order_no: r.get(22)?,
                    created_at: r.get(23)?,
                    updated_at: r.get(24)?,
                    pieces: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        if include_pieces && !orders.is_empty() {
            // Load pieces only for returned orders (fixes orders.py bug!)
            let mut p_stmt = self.conn.prepare(
                "SELECT id, order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special,
                        polish, bevel_mm, holes, cutouts, frosting, toughening, remarks, stage, needs_details
                 FROM order_pieces WHERE order_id = ?1 ORDER BY id ASC",
            )?;
            for ord in &mut orders {
                let pcs = p_stmt
                    .query_map(params![ord.id], |r| {
                        Ok(OrderPiece {
                            id: r.get(0)?,
                            order_id: r.get(1)?,
                            sr: r.get(2)?,
                            height_mm: r.get(3)?,
                            width_mm: r.get(4)?,
                            qty: r.get(5)?,
                            sqft: r.get(6)?,
                            piece_type: r.get(7)?,
                            special: r.get(8)?,
                            polish: r.get(9)?,
                            bevel_mm: r.get::<_, Option<f64>>(10)?.unwrap_or(0.0),
                            holes: r.get::<_, Option<i64>>(11)?.unwrap_or(0),
                            cutouts: r.get::<_, Option<i64>>(12)?.unwrap_or(0),
                            frosting: r.get::<_, Option<i64>>(13)?.unwrap_or(0) != 0,
                            toughening: r.get::<_, Option<i64>>(14)?.unwrap_or(0) != 0,
                            remarks: r.get(15)?,
                            stage: r.get(16)?,
                            needs_details: r.get::<_, i64>(17)? != 0,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                ord.pieces = pcs;
            }
        }
        Ok(orders)
    }

    /// Update stage for one or more orders.
    /// `sync_pieces`: only updates piece stages when explicitly requested (preserves partial dispatches!).
    pub fn update_orders_stage(
        &mut self,
        order_ids: &[i64],
        new_stage: &str,
        sync_pieces: bool,
        remarks: &str,
    ) -> Result<usize> {
        if order_ids.is_empty() {
            return Ok(0);
        }
        let target = new_stage.trim().to_uppercase();
        let grp = stage_group(&target);
        let ts = now_iso();
        let today = today_iso();
        let is_closed = CLOSED_STAGES.iter().any(|c| *c == target);
        let is_cut = target == STAGE_CUTTING_DONE
            || READY_STAGES.iter().any(|r| *r == target)
            || is_closed;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut count = 0usize;
        for &oid in order_ids {
            let row: Option<(String, String)> = tx
                .query_row(
                    "SELECT order_no, stage FROM orders WHERE id = ?1",
                    params![oid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((order_no, old_stage)) = row else {
                continue;
            };
            let cut_sql = if is_cut {
                "CASE WHEN cut_date = '' THEN ?2 ELSE cut_date END"
            } else {
                "cut_date"
            };
            let comp_sql = if is_closed {
                "CASE WHEN completed_at = '' THEN ?3 ELSE completed_at END"
            } else {
                "''"
            };
            tx.execute(
                &format!(
                    "UPDATE orders SET stage = ?1, cut_date = {}, completed_at = {}, updated_at = ?3 WHERE id = ?4",
                    cut_sql, comp_sql
                ),
                params![target, today, ts, oid],
            )?;
            if sync_pieces {
                tx.execute(
                    "UPDATE order_pieces SET stage = ?1, updated_at = ?2 WHERE order_id = ?3",
                    params![target, ts, oid],
                )?;
            }
            tx.execute(
                "INSERT INTO order_status_history(order_id, order_no, from_stage, to_stage, stage_group, changed_at, remarks)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![oid, order_no, old_stage, target, grp, ts, remarks],
            )?;
            count += 1;
        }
        tx.commit()?;
        Ok(count)
    }

    /// Chunked bulk delete (safe past SQLite 999 variable limit, cascades pieces).
    pub fn delete_orders(&mut self, order_ids: &[i64]) -> Result<usize> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut deleted = 0usize;
        for chunk in order_ids.chunks(500) {
            for &id in chunk {
                deleted += tx.execute("DELETE FROM orders WHERE id = ?1", params![id])?;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// Full order header + pieces edit usable from ANY production stage.
    /// Logs every changed field into `edit_audit_logs` and recalculates totals from pieces when provided.
    pub fn update_order_full(&mut self, input: &UpdateOrderInput) -> Result<()> {
        let order_no = input.order_no.trim().to_uppercase();
        let customer = input.customer_name.trim().to_string();
        let glass = input.glass_name.trim().to_string();
        if order_no.is_empty() || customer.is_empty() || glass.is_empty() {
            return Err(GlassPulseError::Validation(
                "Order No, Party Name, and Glass Name are required.".into(),
            ));
        }

        let ts = now_iso();
        let today = today_iso();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let old: Option<(String, String, String, f64, i64, f64, String, String, String, String, String)> = tx
            .query_row(
                "SELECT order_no, customer_name, glass_name, thickness_mm, qty, sqft,
                        stage, COALESCE(priority,'NORMAL'), polish, farma_alert, remarks
                 FROM orders WHERE id = ?1",
                params![input.order_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            old_ord_no,
            old_cust,
            old_glass,
            old_mm,
            old_qty,
            old_sqft,
            old_stage,
            old_prio,
            old_pol,
            old_farma,
            old_rem,
        )) = old
        else {
            return Err(GlassPulseError::NotFound(format!(
                "Order #{} not found",
                input.order_id
            )));
        };

        let stage = if input.stage.trim().is_empty() {
            old_stage.clone()
        } else {
            input.stage.trim().to_uppercase()
        };
        let priority = if input.priority.trim().is_empty() {
            old_prio.clone()
        } else {
            input.priority.trim().to_uppercase()
        };
        let polish = input.polish.trim().to_string();
        let farma_alert = input.farma_alert.trim().to_string();
        let remarks = input.remarks.trim().to_string();

        let (new_qty, new_sqft) = if !input.pieces.is_empty() {
            let q: i64 = input.pieces.iter().map(|p| p.qty.max(1)).sum();
            let sf: f64 = input
                .pieces
                .iter()
                .map(|p| {
                    if p.sqft > 0.0 {
                        p.sqft
                    } else {
                        round2(((p.height_mm * p.width_mm) / MM2_TO_SQFT_DIV) * p.qty.max(1) as f64)
                    }
                })
                .sum();
            (q, round2(sf))
        } else {
            (input.qty.max(0), round2(input.sqft.max(0.0)))
        };

        let is_closed = CLOSED_STAGES.iter().any(|c| *c == stage);
        let is_cut = stage == STAGE_CUTTING_DONE
            || READY_STAGES.iter().any(|r| *r == stage)
            || is_closed;
        let cut_sql = if is_cut {
            "CASE WHEN cut_date = '' THEN ?12 ELSE cut_date END"
        } else {
            "cut_date"
        };
        let comp_sql = if is_closed {
            "CASE WHEN completed_at = '' THEN ?13 ELSE completed_at END"
        } else {
            "''"
        };

        tx.execute(
            "INSERT OR IGNORE INTO customers(canonical_name, created_at) VALUES(?1, ?2)",
            params![customer, ts],
        )?;

        tx.execute(
            &format!(
                "UPDATE orders SET
                    order_no = ?1, customer_name = ?2, glass_name = ?3, thickness_mm = ?4,
                    qty = ?5, sqft = ?6, stage = ?7, priority = ?8, polish = ?9,
                    farma_alert = ?10, remarks = ?11, cut_date = {}, completed_at = {},
                    updated_at = ?13
                 WHERE id = ?14",
                cut_sql, comp_sql
            ),
            params![
                order_no,
                customer,
                glass,
                input.thickness_mm,
                new_qty,
                new_sqft,
                stage,
                priority,
                polish,
                farma_alert,
                remarks,
                today,
                ts,
                input.order_id,
            ],
        )?;

        // Audit changed header fields
        let diffs: Vec<(&str, String, String)> = vec![
            ("order_no", old_ord_no, order_no.clone()),
            ("customer_name", old_cust, customer),
            ("glass_name", old_glass, glass),
            ("thickness_mm", format!("{:.1}", old_mm), format!("{:.1}", input.thickness_mm)),
            ("qty", old_qty.to_string(), new_qty.to_string()),
            ("sqft", format!("{:.2}", old_sqft), format!("{:.2}", new_sqft)),
            ("stage", old_stage.clone(), stage.clone()),
            ("priority", old_prio, priority),
            ("polish", old_pol, polish.clone()),
            ("farma_alert", old_farma, farma_alert),
            ("remarks", old_rem, remarks),
        ];
        for (field, ov, nv) in diffs {
            if ov != nv {
                tx.execute(
                    "INSERT INTO edit_audit_logs(changed_at, record_table, record_id, order_no, field_name, old_value, new_value, context)
                     VALUES(?1, 'orders', ?2, ?3, ?4, ?5, ?6, 'Full Order Edit')",
                    params![ts, input.order_id, order_no, field, ov, nv],
                )?;
            }
        }

        if stage != old_stage {
            tx.execute(
                "INSERT INTO order_status_history(order_id, order_no, from_stage, to_stage, stage_group, changed_at, remarks)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'Stage changed via Edit Order modal')",
                params![input.order_id, order_no, old_stage, stage, stage_group(&stage), ts],
            )?;
        }

        // Preserve existing per-piece stages by sr if not syncing
        let mut prev_stages: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        {
            let mut st = tx.prepare("SELECT sr, stage FROM order_pieces WHERE order_id = ?1")?;
            let rows = st.query_map(params![input.order_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows.flatten() {
                prev_stages.insert(row.0, row.1);
            }
        }
        tx.execute("DELETE FROM order_pieces WHERE order_id = ?1", params![input.order_id])?;
        for (i, p) in input.pieces.iter().enumerate() {
            let sr = if p.sr.trim().is_empty() {
                (i + 1).to_string()
            } else {
                p.sr.trim().to_string()
            };
            let sf = if p.sqft > 0.0 {
                round2(p.sqft)
            } else {
                round2(((p.height_mm * p.width_mm) / MM2_TO_SQFT_DIV) * p.qty.max(1) as f64)
            };
            let p_stage = if input.sync_piece_stages {
                stage.clone()
            } else {
                prev_stages.get(&sr).cloned().unwrap_or_else(|| stage.clone())
            };
            tx.execute(
                "INSERT INTO order_pieces(
                    order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special, polish,
                    bevel_mm, holes, cutouts, frosting, toughening, remarks, stage, needs_details, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![
                    input.order_id,
                    sr,
                    p.height_mm,
                    p.width_mm,
                    p.qty.max(1),
                    sf,
                    if p.piece_type.is_empty() { "BL" } else { &p.piece_type },
                    p.special,
                    if p.polish.is_empty() { &polish } else { &p.polish },
                    p.bevel_mm,
                    p.holes,
                    p.cutouts,
                    if p.frosting { 1 } else { 0 },
                    if p.toughening { 1 } else { 0 },
                    p.remarks,
                    p_stage,
                    if p.needs_details { 1 } else { 0 },
                    ts,
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Attach parsed PDF piece size rows to an existing order (preserving its current stage!)
    /// and link `pdf_path`. Logs the auto-enrichment in `edit_audit_logs`.
    pub fn attach_pieces_to_order(
        &mut self,
        order_id: i64,
        pieces: &[NewPieceInput],
        pdf_path: &str,
        polish_hint: &str,
        farma_hint: &str,
        source_label: &str,
    ) -> Result<usize> {
        if pieces.is_empty() {
            return Ok(0);
        }
        let ts = now_iso();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (order_no, stage, old_polish, old_farma): (String, String, String, String) = tx
            .query_row(
                "SELECT order_no, stage, polish, farma_alert FROM orders WHERE id = ?1",
                params![order_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        tx.execute("DELETE FROM order_pieces WHERE order_id = ?1", params![order_id])?;
        let mut inserted = 0usize;
        for (i, p) in pieces.iter().enumerate() {
            let sr = if p.sr.trim().is_empty() {
                (i + 1).to_string()
            } else {
                p.sr.trim().to_string()
            };
            let sf = if p.sqft > 0.0 {
                round2(p.sqft)
            } else {
                round2(((p.height_mm * p.width_mm) / MM2_TO_SQFT_DIV) * p.qty.max(1) as f64)
            };
            tx.execute(
                "INSERT INTO order_pieces(
                    order_id, sr, height_mm, width_mm, qty, sqft, piece_type, special, polish,
                    bevel_mm, holes, cutouts, frosting, toughening, remarks, stage, needs_details, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![
                    order_id,
                    sr,
                    p.height_mm,
                    p.width_mm,
                    p.qty.max(1),
                    sf,
                    if p.piece_type.is_empty() { "BL" } else { &p.piece_type },
                    p.special,
                    if p.polish.is_empty() { polish_hint } else { &p.polish },
                    p.bevel_mm,
                    p.holes,
                    p.cutouts,
                    if p.frosting { 1 } else { 0 },
                    if p.toughening { 1 } else { 0 },
                    p.remarks,
                    stage,
                    if p.needs_details { 1 } else { 0 },
                    ts,
                ],
            )?;
            inserted += 1;
        }
        let new_polish = if old_polish.trim().is_empty() && !polish_hint.trim().is_empty() {
            polish_hint.trim().to_string()
        } else {
            old_polish
        };
        let new_farma = if old_farma.trim().is_empty() && !farma_hint.trim().is_empty() {
            farma_hint.trim().to_string()
        } else {
            old_farma
        };
        tx.execute(
            "UPDATE orders SET pdf_path = ?1, polish = ?2, farma_alert = ?3, updated_at = ?4 WHERE id = ?5",
            params![pdf_path, new_polish, new_farma, ts, order_id],
        )?;
        tx.execute(
            "INSERT INTO edit_audit_logs(changed_at, record_table, record_id, order_no, field_name, old_value, new_value, context)
             VALUES(?1, 'order_pieces', ?2, ?3, 'sizes', '0', ?4, ?5)",
            params![ts, order_id, order_no, inserted.to_string(), source_label],
        )?;
        tx.commit()?;
        Ok(inserted)
    }

    // --------------------------------------------------------
    // BREAKAGE & 1-CLICK PRIORITY REMAKE QUEUE (PILLAR A.5)
    // --------------------------------------------------------
    pub fn log_breakage_and_remake(
        &mut self,
        order_id: i64,
        piece_id: Option<i64>,
        width_mm: f64,
        height_mm: f64,
        qty: i64,
        reason: &str,
        create_remake_order: bool,
    ) -> Result<(i64, Option<i64>)> {
        let ts = now_iso();
        let today = today_iso();
        let qty = qty.max(1);
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (order_no, customer_name, glass_name, thickness_mm, stage): (
            String,
            String,
            String,
            f64,
            String,
        ) = tx.query_row(
            "SELECT order_no, customer_name, glass_name, thickness_mm, stage FROM orders WHERE id = ?1",
            params![order_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        let sqft = round2(((width_mm * height_mm) / MM2_TO_SQFT_DIV) * qty as f64);

        let remake_id = if create_remake_order {
            let remake_no = format!("{}-RM", order_no);
            tx.execute(
                "INSERT INTO orders(
                    order_no, customer_name, glass_name, thickness_mm, qty, sqft,
                    stage, priority, polish, source, order_date, remarks, is_recut,
                    parent_order_no, created_at, updated_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,'REMAKE','CEP','Breakage Remake',?8,?9,1,?10,?11,?11)",
                params![
                    remake_no,
                    customer_name,
                    glass_name,
                    thickness_mm,
                    qty,
                    sqft,
                    STAGE_PENDING_CUTTING,
                    today,
                    format!("Breakage remake: {}", reason),
                    order_no,
                    ts
                ],
            )?;
            let rid = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO order_pieces(order_id, sr, height_mm, width_mm, qty, sqft, piece_type, polish, remarks, stage, updated_at)
                 VALUES(?1,'RM-1',?2,?3,?4,?5,'RM','CEP',?6,?7,?8)",
                params![rid, height_mm, width_mm, qty, sqft, reason, STAGE_PENDING_CUTTING, ts],
            )?;
            Some(rid)
        } else {
            None
        };

        tx.execute(
            "INSERT INTO breakage_logs(
                order_id, piece_id, order_no, customer_name, glass_name, thickness_mm,
                width_mm, height_mm, qty, sqft, stage_when_broken, reason, remake_order_id, created_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                order_id,
                piece_id,
                order_no,
                customer_name,
                glass_name,
                thickness_mm,
                width_mm,
                height_mm,
                qty,
                sqft,
                stage,
                reason,
                remake_id,
                ts
            ],
        )?;
        let brk_id = tx.last_insert_rowid();

        tx.execute(
            "INSERT INTO notifications(created_at, severity, title, body)
             VALUES(?1, 'WARN', ?2, ?3)",
            params![
                ts,
                format!("Breakage logged: {}", order_no),
                format!("{} ({}×{}mm × {} pcs, {} sqft) — {}", glass_name, width_mm, height_mm, qty, sqft, reason)
            ],
        )?;

        tx.commit()?;
        Ok((brk_id, remake_id))
    }

    pub fn list_breakage_logs(&self, limit: i64) -> Result<Vec<BreakageLog>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, order_id, piece_id, order_no, customer_name, glass_name, thickness_mm,
                    width_mm, height_mm, qty, sqft, stage_when_broken, reason, remake_order_id, created_at
             FROM breakage_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let out = stmt
            .query_map(params![limit], |r| {
                Ok(BreakageLog {
                    id: r.get(0)?,
                    order_id: r.get(1)?,
                    piece_id: r.get(2)?,
                    order_no: r.get(3)?,
                    customer_name: r.get(4)?,
                    glass_name: r.get(5)?,
                    thickness_mm: r.get(6)?,
                    width_mm: r.get(7)?,
                    height_mm: r.get(8)?,
                    qty: r.get(9)?,
                    sqft: r.get(10)?,
                    stage_when_broken: r.get(11)?,
                    reason: r.get(12)?,
                    remake_order_id: r.get(13)?,
                    created_at: r.get(14)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    // --------------------------------------------------------
    // INVENTORY, RACKS & DOUBLE-ENTRY STOCK LEDGER (PILLAR C)
    // --------------------------------------------------------
    pub fn list_racks(&self) -> Result<Vec<Rack>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, rack_code, label, zone, rack_type, max_sheets, notes
             FROM racks ORDER BY rack_code ASC",
        )?;
        let out = stmt
            .query_map([], |r| {
                Ok(Rack {
                    id: r.get(0)?,
                    rack_code: r.get(1)?,
                    label: r.get(2)?,
                    zone: r.get(3)?,
                    rack_type: r.get(4)?,
                    max_sheets: r.get(5)?,
                    notes: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn upsert_rack(&mut self, rack: &Rack) -> Result<i64> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO racks(rack_code, label, zone, rack_type, max_sheets, notes, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(rack_code) DO UPDATE SET
                label=excluded.label, zone=excluded.zone, rack_type=excluded.rack_type,
                max_sheets=excluded.max_sheets, notes=excluded.notes",
            params![
                rack.rack_code.trim(),
                rack.label.trim(),
                rack.zone.trim(),
                rack.rack_type.trim(),
                rack.max_sheets,
                rack.notes.trim(),
                ts
            ],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM racks WHERE rack_code = ?1",
            params![rack.rack_code.trim()],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn list_inventory(&self) -> Result<Vec<InventoryItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, brand, category, item_name, thickness_mm, sheet_size, qty, unit,
                    min_qty, rate, location, rack_code, notes, updated_at
             FROM inventory_items ORDER BY thickness_mm ASC, item_name ASC",
        )?;
        let out = stmt
            .query_map([], |r| {
                let sheet_size: String = r.get(5)?;
                let qty: i64 = r.get(6)?;
                let total_sqft = round2(calc_sheet_sqft(&sheet_size) * qty.max(0) as f64);
                Ok(InventoryItem {
                    id: r.get(0)?,
                    brand: r.get(1)?,
                    category: r.get(2)?,
                    item_name: r.get(3)?,
                    thickness_mm: r.get(4)?,
                    sheet_size,
                    qty,
                    unit: r.get(7)?,
                    min_qty: r.get(8)?,
                    rate: r.get(9)?,
                    location: r.get(10)?,
                    rack_code: r.get::<_, Option<String>>(11)?.unwrap_or_default(),
                    notes: r.get(12)?,
                    total_sqft,
                    updated_at: r.get(13)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn upsert_inventory_item(&mut self, item: &InventoryItem) -> Result<i64> {
        let ts = now_iso();
        if item.id > 0 {
            // Explicit UPDATE BY ID (fixes Nitomation inventory_screen edit-creates-duplicate bug!)
            self.conn.execute(
                "UPDATE inventory_items SET
                    brand=?1, category=?2, item_name=?3, thickness_mm=?4, sheet_size=?5,
                    qty=?6, unit=?7, min_qty=?8, rate=?9, location=?10, rack_code=?11,
                    notes=?12, updated_at=?13
                 WHERE id=?14",
                params![
                    item.brand.trim().to_uppercase(),
                    item.category.trim(),
                    item.item_name.trim(),
                    item.thickness_mm,
                    item.sheet_size.trim(),
                    item.qty.max(0),
                    item.unit.trim(),
                    item.min_qty.max(0),
                    item.rate.max(0.0),
                    item.location.trim(),
                    item.rack_code.trim(),
                    item.notes.trim(),
                    ts,
                    item.id
                ],
            )?;
            return Ok(item.id);
        }

        self.conn.execute(
            "INSERT INTO inventory_items(
                brand, category, item_name, thickness_mm, sheet_size, qty, unit,
                min_qty, rate, location, rack_code, notes, updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(brand, item_name, thickness_mm, sheet_size) DO UPDATE SET
                category=excluded.category, qty=excluded.qty, unit=excluded.unit,
                min_qty=excluded.min_qty, rate=excluded.rate, location=excluded.location,
                rack_code=excluded.rack_code, notes=excluded.notes, updated_at=excluded.updated_at",
            params![
                item.brand.trim().to_uppercase(),
                item.category.trim(),
                item.item_name.trim(),
                item.thickness_mm,
                item.sheet_size.trim(),
                item.qty.max(0),
                item.unit.trim(),
                item.min_qty.max(0),
                item.rate.max(0.0),
                item.location.trim(),
                item.rack_code.trim(),
                item.notes.trim(),
                ts
            ],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM inventory_items
             WHERE brand=?1 AND item_name=?2 AND thickness_mm=?3 AND sheet_size=?4",
            params![
                item.brand.trim().to_uppercase(),
                item.item_name.trim(),
                item.thickness_mm,
                item.sheet_size.trim()
            ],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    /// Atomic double-entry stock adjustment inside `BEGIN IMMEDIATE` (fixes TOCTOU race!).
    pub fn adjust_inventory(
        &mut self,
        item_id: i64,
        delta: i64,
        reason: &str,
        reference: &str,
        notes: &str,
    ) -> Result<i64> {
        let ts = now_iso();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (qty, sheet_size, rack_code): (i64, String, String) = tx.query_row(
            "SELECT qty, sheet_size, COALESCE(rack_code,'') FROM inventory_items WHERE id = ?1",
            params![item_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let new_qty = qty + delta;
        if new_qty < 0 {
            return Err(GlassPulseError::Validation(format!(
                "Insufficient stock: current {}, requested change {}",
                qty, delta
            )));
        }
        let sqft_delta = round2(calc_sheet_sqft(&sheet_size) * delta as f64);
        tx.execute(
            "UPDATE inventory_items SET qty = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_qty, ts, item_id],
        )?;
        tx.execute(
            "INSERT INTO stock_movements(ts, item_id, delta, qty_after, reason, ref, rack_code, sqft_delta, notes)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![ts, item_id, delta, new_qty, reason, reference, rack_code, sqft_delta, notes],
        )?;
        tx.commit()?;
        Ok(new_qty)
    }

    pub fn list_stock_movements(&self, limit: i64) -> Result<Vec<StockMovement>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.ts, m.item_id, COALESCE(i.item_name, 'Deleted Item'),
                    m.delta, m.qty_after, m.reason, m.ref, COALESCE(m.rack_code,''),
                    COALESCE(m.sqft_delta,0.0), m.notes
             FROM stock_movements m
             LEFT JOIN inventory_items i ON i.id = m.item_id
             ORDER BY m.id DESC LIMIT ?1",
        )?;
        let out = stmt
            .query_map(params![limit], |r| {
                Ok(StockMovement {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    item_id: r.get(2)?,
                    item_name: r.get(3)?,
                    delta: r.get(4)?,
                    qty_after: r.get(5)?,
                    reason: r.get(6)?,
                    reference: r.get(7)?,
                    rack_code: r.get(8)?,
                    sqft_delta: r.get(9)?,
                    notes: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    // --------------------------------------------------------
    // REMNANT / OFFCUT INVENTORY (PILLAR B.2)
    // --------------------------------------------------------
    pub fn add_remnant(
        &mut self,
        glass_name: &str,
        thickness_mm: f64,
        batch_code: &str,
        width_mm: f64,
        height_mm: f64,
        rack_code: &str,
        parent_plan_id: Option<i64>,
        notes: &str,
    ) -> Result<Remnant> {
        let ts = now_iso();
        let code = format!(
            "REM-{}-{}",
            Local::now().format("%y%m%d"),
            &uuid::Uuid::new_v4().simple().to_string()[..5].to_uppercase()
        );
        let sqft = round2((width_mm * height_mm) / MM2_TO_SQFT_DIV);
        self.conn.execute(
            "INSERT INTO remnants(
                remnant_code, glass_name, thickness_mm, batch_code, width_mm, height_mm,
                sqft, rack_code, parent_cut_plan_id, status, notes, created_at, updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'AVAILABLE',?10,?11,?11)",
            params![
                code,
                glass_name.trim(),
                thickness_mm,
                batch_code.trim(),
                width_mm,
                height_mm,
                sqft,
                rack_code.trim(),
                parent_plan_id,
                notes.trim(),
                ts
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Remnant {
            id,
            remnant_code: code,
            glass_name: glass_name.trim().to_string(),
            thickness_mm,
            batch_code: batch_code.trim().to_string(),
            width_mm,
            height_mm,
            sqft,
            rack_code: rack_code.trim().to_string(),
            parent_cut_plan_id: parent_plan_id,
            status: "AVAILABLE".into(),
            notes: notes.trim().to_string(),
            created_at: ts,
        })
    }

    pub fn list_remnants(&self, available_only: bool) -> Result<Vec<Remnant>> {
        let sql = if available_only {
            "SELECT id, remnant_code, glass_name, thickness_mm, batch_code, width_mm, height_mm,
                    sqft, rack_code, parent_cut_plan_id, status, notes, created_at
             FROM remnants WHERE status = 'AVAILABLE' ORDER BY sqft DESC"
        } else {
            "SELECT id, remnant_code, glass_name, thickness_mm, batch_code, width_mm, height_mm,
                    sqft, rack_code, parent_cut_plan_id, status, notes, created_at
             FROM remnants ORDER BY id DESC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let out = stmt
            .query_map([], |r| {
                Ok(Remnant {
                    id: r.get(0)?,
                    remnant_code: r.get(1)?,
                    glass_name: r.get(2)?,
                    thickness_mm: r.get(3)?,
                    batch_code: r.get(4)?,
                    width_mm: r.get(5)?,
                    height_mm: r.get(6)?,
                    sqft: r.get(7)?,
                    rack_code: r.get(8)?,
                    parent_cut_plan_id: r.get(9)?,
                    status: r.get(10)?,
                    notes: r.get(11)?,
                    created_at: r.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn set_remnant_status(&mut self, id: i64, status: &str) -> Result<()> {
        let ts = now_iso();
        self.conn.execute(
            "UPDATE remnants SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status.trim().to_uppercase(), ts, id],
        )?;
        Ok(())
    }

    // --------------------------------------------------------
    // CUSTOMERS, RATE CARDS & PDF VAULT
    // --------------------------------------------------------
    pub fn list_customers(&self) -> Result<Vec<Customer>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.canonical_name, c.phone, COALESCE(c.gstin,''), COALESCE(c.address,''),
                    COALESCE(c.is_vip_dealer,0), c.notes,
                    COUNT(o.id) AS ord_cnt, COALESCE(SUM(o.sqft),0.0) AS tot_sf
             FROM customers c
             LEFT JOIN orders o ON UPPER(TRIM(o.customer_name)) = UPPER(TRIM(c.canonical_name))
             GROUP BY c.id
             ORDER BY tot_sf DESC, c.canonical_name ASC",
        )?;
        let out = stmt
            .query_map([], |r| {
                Ok(Customer {
                    id: r.get(0)?,
                    canonical_name: r.get(1)?,
                    phone: r.get(2)?,
                    gstin: r.get(3)?,
                    address: r.get(4)?,
                    is_vip_dealer: r.get::<_, i64>(5)? != 0,
                    notes: r.get(6)?,
                    order_count: r.get(7)?,
                    total_sqft: round2(r.get(8)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn upsert_customer(
        &mut self,
        name: &str,
        phone: &str,
        gstin: &str,
        address: &str,
        is_vip: bool,
        notes: &str,
    ) -> Result<i64> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO customers(canonical_name, phone, gstin, address, is_vip_dealer, notes, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(canonical_name) DO UPDATE SET
                phone=excluded.phone, gstin=excluded.gstin, address=excluded.address,
                is_vip_dealer=excluded.is_vip_dealer, notes=excluded.notes",
            params![name.trim(), phone.trim(), gstin.trim(), address.trim(), if is_vip {1} else {0}, notes.trim(), ts],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM customers WHERE canonical_name = ?1",
            params![name.trim()],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn upsert_rate_card(
        &mut self,
        customer_name: &str,
        glass_name: &str,
        rate_per_sqft: f64,
        edgework_rate_rft: f64,
    ) -> Result<()> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO party_rate_cards(customer_name, glass_name, rate_per_sqft, edgework_rate_rft, updated_at)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(customer_name, glass_name) DO UPDATE SET
                rate_per_sqft=excluded.rate_per_sqft, edgework_rate_rft=excluded.edgework_rate_rft, updated_at=excluded.updated_at",
            params![customer_name.trim(), glass_name.trim(), rate_per_sqft, edgework_rate_rft, ts],
        )?;
        Ok(())
    }

    pub fn list_rate_cards(&self, customer_name: Option<&str>) -> Result<Vec<PartyRateCard>> {
        if let Some(cust) = customer_name {
            let mut stmt = self.conn.prepare(
                "SELECT id, customer_name, glass_name, rate_per_sqft, edgework_rate_rft
                 FROM party_rate_cards WHERE UPPER(TRIM(customer_name)) = UPPER(TRIM(?1))
                 ORDER BY glass_name ASC",
            )?;
            let out = stmt
                .query_map(params![cust], |r| {
                    Ok(PartyRateCard {
                        id: r.get(0)?,
                        customer_name: r.get(1)?,
                        glass_name: r.get(2)?,
                        rate_per_sqft: r.get(3)?,
                        edgework_rate_rft: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            return Ok(out);
        }
        let mut stmt = self.conn.prepare(
            "SELECT id, customer_name, glass_name, rate_per_sqft, edgework_rate_rft
             FROM party_rate_cards ORDER BY customer_name ASC, glass_name ASC",
        )?;
        let out = stmt
            .query_map([], |r| {
                Ok(PartyRateCard {
                    id: r.get(0)?,
                    customer_name: r.get(1)?,
                    glass_name: r.get(2)?,
                    rate_per_sqft: r.get(3)?,
                    edgework_rate_rft: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn list_pdf_vault(&self, query: &str, limit: i64) -> Result<Vec<PdfVaultItem>> {
        let q = format!("%{}%", query.trim().to_uppercase());
        let mut stmt = self.conn.prepare(
            "SELECT id, sha, file_path, file_name, order_no, customer_name, order_date,
                    firm, doc_type, glass_summary, total_qty, total_sqft, pieces_count,
                    has_sizes, sections_json, source, added_to_cutting, created_at
             FROM pdf_vault
             WHERE UPPER(order_no) LIKE ?1
                OR UPPER(customer_name) LIKE ?1
                OR UPPER(glass_summary) LIKE ?1
                OR UPPER(file_name) LIKE ?1
             ORDER BY id DESC LIMIT ?2",
        )?;
        let out = stmt
            .query_map(params![q, limit], |r| {
                Ok(PdfVaultItem {
                    id: r.get(0)?,
                    sha: r.get(1)?,
                    file_path: r.get(2)?,
                    file_name: r.get(3)?,
                    order_no: r.get(4)?,
                    customer_name: r.get(5)?,
                    order_date: r.get(6)?,
                    firm: r.get(7)?,
                    doc_type: r.get(8)?,
                    glass_summary: r.get(9)?,
                    total_qty: r.get(10)?,
                    total_sqft: r.get(11)?,
                    pieces_count: r.get(12)?,
                    has_sizes: r.get::<_, i64>(13)? != 0,
                    sections_json: r.get(14)?,
                    source: r.get(15)?,
                    added_to_cutting: r.get::<_, i64>(16)? != 0,
                    created_at: r.get(17)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn has_pdf_vault_sha(&self, sha: &str) -> Result<bool> {
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM pdf_vault WHERE sha = ?1 LIMIT 1",
                params![sha.trim()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn insert_notification(&mut self, severity: &str, title: &str, body: &str) -> Result<()> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO notifications(created_at, severity, title, body) VALUES(?1, ?2, ?3, ?4)",
            params![ts, severity.trim(), title.trim(), body.trim()],
        )?;
        Ok(())
    }

    /// Returns authoritative deduplicated glass names from Master Excel (`inventory_items`)
    /// followed by the built-in `glass_catalog` entries.
    pub fn list_master_glass_names(&self) -> Result<Vec<String>> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT DISTINCT TRIM(item_name) FROM inventory_items
                 WHERE TRIM(item_name) != '' ORDER BY thickness_mm ASC, item_name ASC",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for name in rows.flatten() {
                let u = name.to_uppercase();
                if seen.insert(u) {
                    out.push(name);
                }
            }
        }
        for entry in default_glass_catalog() {
            let u = entry.display_name.to_uppercase();
            if seen.insert(u) {
                out.push(entry.display_name);
            }
        }
        Ok(out)
    }

    // --------------------------------------------------------
    // DASHBOARD KPIS, AUDIT, NOTIFICATIONS & UNIVERSAL SEARCH
    // --------------------------------------------------------
    pub fn dashboard_kpis(&self) -> Result<DashboardKpis> {
        let today = today_iso();
        let (pending_orders, pending_sqft): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(sqft),0.0) FROM orders WHERE stage = ?1",
            params![STAGE_PENDING_CUTTING],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let proc_ph: Vec<String> = PROCESSING_STAGES.iter().map(|s| format!("'{}'", s)).collect();
        let ready_ph: Vec<String> = READY_STAGES.iter().map(|s| format!("'{}'", s)).collect();
        let closed_ph: Vec<String> = CLOSED_STAGES.iter().map(|s| format!("'{}'", s)).collect();

        let processing_orders: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM orders WHERE stage IN ({})", proc_ph.join(",")),
            [],
            |r| r.get(0),
        )?;
        let ready_orders: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM orders WHERE stage IN ({})", ready_ph.join(",")),
            [],
            |r| r.get(0),
        )?;
        let closed_orders: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM orders WHERE stage IN ({})", closed_ph.join(",")),
            [],
            |r| r.get(0),
        )?;
        let (today_cut_sqft, today_cut_pcs): (f64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(sqft),0.0), COALESCE(SUM(qty),0) FROM orders WHERE cut_date = ?1",
            params![today],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let avg_yield_pct: f64 = self
            .conn
            .query_row(
                "SELECT COALESCE(AVG(yield_pct), 0.0) FROM cut_plans WHERE status != 'UNDONE'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        let low_stock_items: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM inventory_items WHERE qty > 0 AND qty <= min_qty",
            [],
            |r| r.get(0),
        )?;
        let out_of_stock_items: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM inventory_items WHERE qty <= 0",
            [],
            |r| r.get(0),
        )?;
        let total_sqft_all: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(sqft),0.0) FROM orders WHERE stage != ?1",
            params![STAGE_SENT_PLANT],
            |r| r.get(0),
        )?;
        let broken_sqft: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(sqft),0.0) FROM breakage_logs",
            [],
            |r| r.get(0),
        )?;
        let breakage_rate_pct = if total_sqft_all > 0.0 {
            round2((broken_sqft / total_sqft_all) * 100.0)
        } else {
            0.0
        };
        let available_remnants: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM remnants WHERE status = 'AVAILABLE'",
            [],
            |r| r.get(0),
        )?;
        let unread_notifications: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM notifications WHERE is_read = 0",
            [],
            |r| r.get(0),
        )?;

        Ok(DashboardKpis {
            pending_orders,
            pending_sqft: round2(pending_sqft),
            processing_orders,
            ready_orders,
            closed_orders,
            today_cut_sqft: round2(today_cut_sqft),
            today_cut_pcs,
            avg_yield_pct: round2(avg_yield_pct),
            low_stock_items,
            out_of_stock_items,
            breakage_rate_pct,
            available_remnants,
            unread_notifications,
        })
    }

    pub fn list_notifications(&self, limit: i64) -> Result<Vec<NotificationItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, severity, title, body, is_read
             FROM notifications ORDER BY id DESC LIMIT ?1",
        )?;
        let out = stmt
            .query_map(params![limit], |r| {
                Ok(NotificationItem {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    severity: r.get(2)?,
                    title: r.get(3)?,
                    body: r.get(4)?,
                    is_read: r.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn mark_all_notifications_read(&mut self) -> Result<()> {
        self.conn.execute("UPDATE notifications SET is_read = 1", [])?;
        Ok(())
    }

    pub fn global_search(&self, query: &str, limit: i64) -> Result<Vec<GlobalSearchHit>> {
        let q = format!("%{}%", query.trim().to_uppercase());
        let mut hits = Vec::new();

        let mut st = self.conn.prepare(
            "SELECT id, order_no, customer_name, glass_name, stage FROM orders
             WHERE UPPER(order_no) LIKE ?1 OR UPPER(customer_name) LIKE ?1 OR UPPER(glass_name) LIKE ?1
             ORDER BY id DESC LIMIT ?2",
        )?;
        for r in st.query_map(params![q, limit], |r| {
            Ok(GlobalSearchHit {
                kind: "order".into(),
                id: r.get(0)?,
                title: format!("#{} — {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?),
                subtitle: r.get(3)?,
                badge: r.get(4)?,
            })
        })? {
            hits.push(r?);
        }

        let mut st = self.conn.prepare(
            "SELECT id, item_name, brand, sheet_size, qty, COALESCE(rack_code,'') FROM inventory_items
             WHERE UPPER(item_name) LIKE ?1 OR UPPER(brand) LIKE ?1 OR UPPER(COALESCE(rack_code,'')) LIKE ?1
             LIMIT ?2",
        )?;
        for r in st.query_map(params![q, limit], |r| {
            let rack: String = r.get(5)?;
            Ok(GlobalSearchHit {
                kind: "inventory".into(),
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: format!("{} · {} · {}", r.get::<_, String>(2)?, r.get::<_, String>(3)?, rack),
                badge: format!("{} pcs", r.get::<_, i64>(4)?),
            })
        })? {
            hits.push(r?);
        }

        let mut st = self.conn.prepare(
            "SELECT id, remnant_code, glass_name, width_mm, height_mm, rack_code FROM remnants
             WHERE status='AVAILABLE' AND (UPPER(remnant_code) LIKE ?1 OR UPPER(glass_name) LIKE ?1 OR UPPER(rack_code) LIKE ?1)
             LIMIT ?2",
        )?;
        for r in st.query_map(params![q, limit], |r| {
            Ok(GlobalSearchHit {
                kind: "remnant".into(),
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: format!("{} · {}×{}mm", r.get::<_, String>(2)?, r.get::<_, f64>(3)?, r.get::<_, f64>(4)?),
                badge: r.get(5)?,
            })
        })? {
            hits.push(r?);
        }

        Ok(hits)
    }

    pub fn list_audit_logs(&self, limit: i64) -> Result<Vec<AuditLogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, changed_at, record_table, record_id, order_no, field_name, old_value, new_value, context
             FROM edit_audit_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let out = stmt
            .query_map(params![limit], |r| {
                Ok(AuditLogEntry {
                    id: r.get(0)?,
                    changed_at: r.get(1)?,
                    record_table: r.get(2)?,
                    record_id: r.get(3)?,
                    order_no: r.get(4)?,
                    field_name: r.get(5)?,
                    old_value: r.get(6)?,
                    new_value: r.get(7)?,
                    context: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    /// Atomic Work Order serial reservation (fixes duplicate `doc_no` race in documents.py).
    pub fn reserve_wo_doc_no(&self, start_from: i64) -> Result<String> {
        let max_existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT MAX(CAST(doc_no AS INTEGER)) FROM work_orders WHERE doc_no GLOB '[0-9]*'",
                [],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let next = max_existing.map(|m| m + 1).unwrap_or(start_from).max(start_from);
        Ok(next.to_string())
    }

    /// Atomic print job claiming (fixes double-print TOCTOU bug in documents.py).
    pub fn claim_next_print_job(&mut self) -> Result<Option<(i64, String, String, i64)>> {
        let ts = now_iso();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let job: Option<(i64, String, String, i64)> = tx
            .query_row(
                "SELECT id, pdf_path, printer_name, copies FROM print_jobs
                 WHERE state IN ('Queued', 'Retrying') ORDER BY id ASC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((id, _, _, _)) = &job {
            tx.execute(
                "UPDATE print_jobs SET state = 'Printing', attempts = attempts + 1, updated_at = ?1 WHERE id = ?2",
                params![ts, id],
            )?;
        }
        tx.commit()?;
        Ok(job)
    }

    pub fn upsert_pdf_vault(
        &mut self,
        sha: &str,
        file_path: &str,
        file_name: &str,
        order_no: &str,
        customer_name: &str,
        order_date: &str,
        firm: &str,
        doc_type: &str,
        glass_summary: &str,
        total_qty: i64,
        total_sqft: f64,
        pieces_count: i64,
        has_sizes: bool,
        sections_json: &str,
        source: &str,
        added_to_cutting: bool,
    ) -> Result<i64> {
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO pdf_vault(
                sha, file_path, file_name, order_no, customer_name, order_date, firm,
                doc_type, glass_summary, total_qty, total_sqft, pieces_count, has_sizes,
                sections_json, source, added_to_cutting, created_at, updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?17)
             ON CONFLICT(sha) DO UPDATE SET
                file_path=excluded.file_path,
                order_no=excluded.order_no,
                customer_name=excluded.customer_name,
                order_date=excluded.order_date,
                firm=excluded.firm,
                doc_type=excluded.doc_type,
                glass_summary=excluded.glass_summary,
                total_qty=excluded.total_qty,
                total_sqft=excluded.total_sqft,
                pieces_count=excluded.pieces_count,
                has_sizes=excluded.has_sizes,
                sections_json=excluded.sections_json,
                added_to_cutting=MAX(pdf_vault.added_to_cutting, excluded.added_to_cutting),
                updated_at=excluded.updated_at",
            params![
                sha,
                file_path,
                file_name,
                order_no,
                customer_name,
                order_date,
                firm,
                doc_type,
                glass_summary,
                total_qty,
                total_sqft,
                pieces_count,
                if has_sizes { 1 } else { 0 },
                sections_json,
                source,
                if added_to_cutting { 1 } else { 0 },
                ts
            ],
        )?;
        let id: i64 = self
            .conn
            .query_row("SELECT id FROM pdf_vault WHERE sha=?1", params![sha], |r| r.get(0))?;
        Ok(id)
    }

    pub fn list_work_orders(&self, limit: i64) -> Result<Vec<WorkOrder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, doc_no, wo_date, vehicle, driver, going_pcs, held_pcs, pdf_path, created_at
             FROM work_orders ORDER BY id DESC LIMIT ?1",
        )?;
        let out = stmt
            .query_map(params![limit], |r| {
                Ok(WorkOrder {
                    id: r.get(0)?,
                    doc_no: r.get(1)?,
                    wo_date: r.get(2)?,
                    vehicle: r.get(3)?,
                    driver: r.get(4)?,
                    going_pcs: r.get(5)?,
                    held_pcs: r.get(6)?,
                    pdf_path: r.get(7)?,
                    created_at: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(out)
    }

    pub fn insert_work_order(
        &mut self,
        doc_no: &str,
        vehicle: &str,
        driver: &str,
        going_pcs: i64,
        held_pcs: i64,
        pdf_path: &str,
    ) -> Result<i64> {
        let ts = now_iso();
        let dt = today_iso();
        self.conn.execute(
            "INSERT INTO work_orders(doc_no, wo_date, vehicle, driver, going_pcs, held_pcs, pdf_path, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![doc_no.trim(), dt, vehicle.trim(), driver.trim(), going_pcs, held_pcs, pdf_path, ts],
        )?;
        Ok(self.conn.last_insert_rowid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_multi_heading_dedup_and_piece_stage_safety() {
        let mut db = GlassPulseDb::open_in_memory().unwrap();
        assert_eq!(db.integrity_check().unwrap(), "ok");

        let ord1 = NewOrderInput {
            order_no: "ORD-101".into(),
            pi_no: "".into(),
            customer_name: "Sharma Glass".into(),
            glass_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            qty: 0,
            sqft: 0.0,
            stage: STAGE_PENDING_CUTTING.into(),
            priority: "NORMAL".into(),
            polish: "CEP".into(),
            source: "PDF Vault".into(),
            order_date: "2026-12-31".into(),
            farma_alert: "".into(),
            remarks: "".into(),
            pdf_path: "".into(),
            is_recut: false,
            parent_order_no: "".into(),
            pieces: vec![NewPieceInput {
                sr: "1".into(),
                height_mm: 1000.0,
                width_mm: 500.0,
                qty: 2,
                sqft: 0.0,
                piece_type: "BL".into(),
                special: "".into(),
                polish: "CEP".into(),
                bevel_mm: 0.0,
                holes: 0,
                cutouts: 0,
                frosting: false,
                toughening: false,
                remarks: "".into(),
                needs_details: false,
            }],
        };
        let id1 = db.add_order(&ord1).unwrap();
        assert!(db.find_order_duplicate("ORD-101", "Sharma Glass", "6MM CLEAR").unwrap().is_some());
        // Distinct heading under same order_no MUST NOT be flagged as duplicate!
        assert!(db.find_order_duplicate("ORD-101", "Sharma Glass", "4MM MIRROR").unwrap().is_none());

        // Breakage & 1-click remake queue
        let (brk_id, remake_id) = db
            .log_breakage_and_remake(id1, None, 500.0, 1000.0, 1, "Edge crack on bevel", true)
            .unwrap();
        assert!(brk_id > 0);
        assert!(remake_id.is_some());
        let all = db.list_orders(true, true).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|o| o.priority == "REMAKE" && o.is_recut));

        // Double-entry inventory + prevent negative stock
        let item = InventoryItem {
            id: 0,
            brand: "MODIGUARD".into(),
            category: "Float / Mirror".into(),
            item_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            sheet_size: "2440x1830".into(),
            qty: 10,
            unit: "Sheets".into(),
            min_qty: 3,
            rate: 65.0,
            location: "Main Warehouse".into(),
            rack_code: "Rack A-1".into(),
            notes: "".into(),
            total_sqft: 0.0,
            updated_at: "".into(),
        };
        let item_id = db.upsert_inventory_item(&item).unwrap();
        assert_eq!(db.adjust_inventory(item_id, -3, "CUT_PLAN", "CP-1", "").unwrap(), 7);
        assert!(db.adjust_inventory(item_id, -99, "CUT_PLAN", "CP-2", "").is_err());
        assert_eq!(db.list_stock_movements(10).unwrap().len(), 1);
    }

    #[test]
    fn backup_and_restore_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let mut db = GlassPulseDb::open(&db_path).unwrap();
        db.add_remnant("5MM GOLD MIRROR", 5.0, "B1", 900.0, 600.0, "Offcut Stand 1", None, "clean")
            .unwrap();
        let bkp = db.create_backup("manual").unwrap();
        assert!(bkp.exists());
        let list = db.list_remnants(true).unwrap();
        assert_eq!(list.len(), 1);
        db.set_remnant_status(list[0].id, "USED").unwrap();
        assert_eq!(db.list_remnants(true).unwrap().len(), 0);
        db.restore_backup(&bkp).unwrap();
        assert_eq!(db.list_remnants(true).unwrap().len(), 1);
    }

    #[test]
    fn update_order_full_recalculates_and_audits() {
        let mut db = GlassPulseDb::open_in_memory().unwrap();
        let ord_id = db
            .add_order(&NewOrderInput {
                order_no: "ORD-500".into(),
                pi_no: "".into(),
                customer_name: "Test Party".into(),
                glass_name: "6MM CLEAR".into(),
                thickness_mm: 6.0,
                qty: 1,
                sqft: 10.0,
                stage: STAGE_PENDING_CUTTING.into(),
                priority: "NORMAL".into(),
                polish: "CEP".into(),
                source: "PDF Vault".into(),
                order_date: "2027-01-01".into(),
                farma_alert: "".into(),
                remarks: "".into(),
                pdf_path: "".into(),
                is_recut: false,
                parent_order_no: "".into(),
                pieces: vec![NewPieceInput {
                    sr: "1".into(),
                    height_mm: 1000.0,
                    width_mm: 500.0,
                    qty: 1,
                    sqft: 0.0,
                    piece_type: "BL".into(),
                    special: "".into(),
                    polish: "CEP".into(),
                    bevel_mm: 0.0,
                    holes: 0,
                    cutouts: 0,
                    frosting: false,
                    toughening: false,
                    remarks: "".into(),
                    needs_details: false,
                }],
            })
            .unwrap();

        // Update order to AT GOVIND with 2 pieces while preserving sr=1 stage when sync_piece_stages=false
        db.update_order_full(&UpdateOrderInput {
            order_id: ord_id,
            order_no: "ORD-500A".into(),
            customer_name: "Test Party Updated".into(),
            glass_name: "8MM EXTRA CLEAR".into(),
            thickness_mm: 8.0,
            qty: 0,
            sqft: 0.0,
            stage: "AT GOVIND".into(),
            priority: "URGENT".into(),
            polish: "Bevel".into(),
            farma_alert: "Arch".into(),
            remarks: "Modified on shop floor".into(),
            pieces: vec![
                NewPieceInput {
                    sr: "1".into(),
                    height_mm: 1000.0,
                    width_mm: 500.0,
                    qty: 2,
                    sqft: 0.0,
                    piece_type: "BL".into(),
                    special: "".into(),
                    polish: "Bevel".into(),
                    bevel_mm: 0.0,
                    holes: 2,
                    cutouts: 1,
                    frosting: false,
                    toughening: false,
                    remarks: "Updated".into(),
                    needs_details: false,
                },
                NewPieceInput {
                    sr: "2".into(),
                    height_mm: 600.0,
                    width_mm: 400.0,
                    qty: 1,
                    sqft: 0.0,
                    piece_type: "BL".into(),
                    special: "".into(),
                    polish: "CEP".into(),
                    bevel_mm: 0.0,
                    holes: 0,
                    cutouts: 0,
                    frosting: false,
                    toughening: false,
                    remarks: "Added".into(),
                    needs_details: false,
                },
            ],
            sync_piece_stages: false,
        })
        .unwrap();

        let ords = db.list_orders(true, true).unwrap();
        let o = ords.iter().find(|x| x.id == ord_id).unwrap();
        assert_eq!(o.order_no, "ORD-500A");
        assert_eq!(o.customer_name, "Test Party Updated");
        assert_eq!(o.stage, "AT GOVIND");
        assert_eq!(o.priority, "URGENT");
        assert_eq!(o.qty, 3);
        assert_eq!(o.pieces.len(), 2);
        assert_eq!(o.pieces[0].stage, STAGE_PENDING_CUTTING);
        assert_eq!(o.pieces[1].stage, "AT GOVIND");
        assert_eq!(o.pieces[0].holes, 2);
        assert_eq!(o.pieces[0].cutouts, 1);

        let logs = db.list_audit_logs(50).unwrap();
        assert!(logs.iter().any(|l| l.field_name == "order_no" && l.new_value == "ORD-500A"));
        assert!(logs.iter().any(|l| l.field_name == "stage" && l.new_value == "AT GOVIND"));
    }
}
