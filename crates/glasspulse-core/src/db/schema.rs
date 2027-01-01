/// Complete GlassPulse v2.0 Pro SQLite schema.
/// Preserves 100% of all 22 Nitomation v4.0 tables + 15 indexes,
/// and adds WMS Racks, Remnants, 2D Cut Plans, Double-Entry Stock Ledger,
/// Breakage/Remake Queue, Party Rate Cards, Quotations/Challans, and Glass Catalog.
pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- ============================================================
-- LEGACY-COMPATIBLE TABLES (ALL 22 FROM NITOMATION v4.0)
-- ============================================================

CREATE TABLE IF NOT EXISTS customers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    canonical_name TEXT NOT NULL UNIQUE,
    phone TEXT DEFAULT '',
    gstin TEXT DEFAULT '',
    address TEXT DEFAULT '',
    is_vip_dealer INTEGER DEFAULT 0,
    notes TEXT DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS customer_aliases (
    alias_name TEXT PRIMARY KEY,
    canonical_name TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS racks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    rack_code TEXT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    zone TEXT DEFAULT 'Main Warehouse',
    rack_type TEXT DEFAULT 'A-Frame', -- A-Frame | Crate | Offcut Stand | Bay
    max_sheets INTEGER DEFAULT 50,
    notes TEXT DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS inventory_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    brand TEXT NOT NULL DEFAULT '',
    category TEXT NOT NULL DEFAULT 'Float / Mirror',
    item_name TEXT NOT NULL,
    thickness_mm REAL DEFAULT 0.0,
    sheet_size TEXT NOT NULL DEFAULT '',
    qty INTEGER NOT NULL DEFAULT 0,
    unit TEXT NOT NULL DEFAULT 'Sheets',
    min_qty INTEGER NOT NULL DEFAULT 5,
    rate REAL DEFAULT 0.0,
    location TEXT DEFAULT 'Main Warehouse',
    rack_code TEXT DEFAULT '',
    notes TEXT DEFAULT '',
    updated_at TEXT NOT NULL,
    UNIQUE(brand, item_name, thickness_mm, sheet_size)
);

CREATE TABLE IF NOT EXISTS stock_movements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts TEXT NOT NULL,
    item_id INTEGER NOT NULL,
    delta INTEGER NOT NULL,
    qty_after INTEGER NOT NULL,
    reason TEXT DEFAULT '',
    ref TEXT DEFAULT '',
    rack_code TEXT DEFAULT '',
    sqft_delta REAL DEFAULT 0.0,
    notes TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL,
    pi_no TEXT DEFAULT '',
    customer_name TEXT NOT NULL,
    glass_name TEXT NOT NULL,
    thickness_mm REAL DEFAULT 0.0,
    qty INTEGER DEFAULT 0,
    sqft REAL DEFAULT 0.0,
    stage TEXT NOT NULL DEFAULT 'PENDING AT CUTTING',
    priority TEXT DEFAULT 'NORMAL', -- NORMAL | URGENT | REMAKE
    polish TEXT DEFAULT 'RG',
    delivery_mode TEXT DEFAULT '',
    source TEXT DEFAULT 'Manual Entry',
    order_date TEXT NOT NULL,
    cut_date TEXT DEFAULT '',
    expected_delivery_date TEXT DEFAULT '',
    completed_at TEXT DEFAULT '',
    amount REAL DEFAULT 0.0,
    farma_alert TEXT DEFAULT '',
    remarks TEXT DEFAULT '',
    pdf_path TEXT DEFAULT '',
    is_recut INTEGER DEFAULT 0,
    parent_order_no TEXT DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS order_pieces (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    sr TEXT NOT NULL,
    height_mm REAL DEFAULT 0.0,
    width_mm REAL DEFAULT 0.0,
    qty INTEGER DEFAULT 1,
    sqft REAL DEFAULT 0.0,
    piece_type TEXT DEFAULT 'BL',
    special TEXT DEFAULT '',
    polish TEXT DEFAULT 'RG',
    bevel_mm REAL DEFAULT 0.0,
    holes INTEGER DEFAULT 0,
    cutouts INTEGER DEFAULT 0,
    frosting INTEGER DEFAULT 0,
    toughening INTEGER DEFAULT 0,
    remarks TEXT DEFAULT '',
    stage TEXT DEFAULT 'PENDING AT CUTTING',
    needs_details INTEGER DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS order_status_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL,
    order_no TEXT DEFAULT '',
    from_stage TEXT DEFAULT '',
    to_stage TEXT NOT NULL,
    stage_group TEXT DEFAULT '',
    changed_at TEXT NOT NULL,
    remarks TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS work_orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_no TEXT NOT NULL UNIQUE,
    wo_date TEXT NOT NULL,
    vehicle TEXT DEFAULT '',
    driver TEXT DEFAULT '',
    going_pcs INTEGER DEFAULT 0,
    held_pcs INTEGER DEFAULT 0,
    pdf_path TEXT DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS archive_reports (
    report_date TEXT PRIMARY KEY,
    file_name TEXT DEFAULT '',
    source TEXT DEFAULT '',
    wo_doc_no TEXT DEFAULT '',
    today_cut_qty INTEGER DEFAULT 0,
    today_cut_sqft REAL DEFAULT 0.0,
    prev_cut_qty INTEGER DEFAULT 0,
    prev_cut_sqft REAL DEFAULT 0.0,
    pending_qty INTEGER DEFAULT 0,
    pending_sqft REAL DEFAULT 0.0,
    sheets_used_total INTEGER DEFAULT 0,
    total_glass_stock INTEGER DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS archive_orders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    report_date TEXT NOT NULL,
    section TEXT DEFAULT '',
    order_no TEXT DEFAULT '',
    customer_name TEXT DEFAULT '',
    glass_name TEXT DEFAULT '',
    qty INTEGER DEFAULT 0,
    sqft REAL DEFAULT 0.0,
    status TEXT DEFAULT 'DELIVERED',
    order_date TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS sheets_used_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    report_date TEXT NOT NULL,
    glass_desc TEXT DEFAULT '',
    sheet_size TEXT DEFAULT '',
    qty INTEGER DEFAULT 0
);

CREATE TABLE IF NOT EXISTS inbox_documents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    source TEXT DEFAULT '',
    file_path TEXT NOT NULL,
    sha TEXT DEFAULT '',
    order_no TEXT DEFAULT '',
    customer_name TEXT DEFAULT '',
    detection_status TEXT DEFAULT 'Detected',
    confidence INTEGER DEFAULT 0,
    stock_summary TEXT DEFAULT '',
    message TEXT DEFAULT '',
    printed INTEGER DEFAULT 0,
    error_detail TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS print_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    order_no TEXT DEFAULT '',
    customer_name TEXT DEFAULT '',
    pdf_path TEXT NOT NULL,
    sha TEXT DEFAULT '',
    printer_name TEXT DEFAULT '',
    copies INTEGER DEFAULT 1,
    state TEXT NOT NULL DEFAULT 'Queued',
    attempts INTEGER DEFAULT 0,
    max_retries INTEGER DEFAULT 3,
    source TEXT DEFAULT '',
    last_error TEXT DEFAULT '',
    diagnostic TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS printed_hashes (
    sha TEXT PRIMARY KEY,
    order_no TEXT DEFAULT '',
    source TEXT DEFAULT '',
    printed_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scanned_files (
    sig TEXT PRIMARY KEY,
    path TEXT DEFAULT '',
    status TEXT DEFAULT '',
    scanned_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS gmail_synced (
    uid_key TEXT PRIMARY KEY,
    subject TEXT DEFAULT '',
    report_date TEXT DEFAULT '',
    synced_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS edit_audit_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    changed_at TEXT NOT NULL,
    record_table TEXT NOT NULL,
    record_id INTEGER NOT NULL,
    order_no TEXT DEFAULT '',
    field_name TEXT NOT NULL,
    old_value TEXT DEFAULT '',
    new_value TEXT DEFAULT '',
    context TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS data_quality_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    source_ref TEXT DEFAULT '',
    original_value TEXT NOT NULL,
    suggested_value TEXT DEFAULT '',
    reason TEXT NOT NULL,
    confidence INTEGER DEFAULT 0,
    approval_status TEXT DEFAULT 'PENDING'
);

CREATE TABLE IF NOT EXISTS notifications (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at TEXT NOT NULL,
    severity TEXT DEFAULT 'INFO',
    title TEXT NOT NULL,
    body TEXT DEFAULT '',
    is_read INTEGER DEFAULT 0
);

CREATE TABLE IF NOT EXISTS migration_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    migrated_at TEXT NOT NULL,
    legacy_source TEXT NOT NULL,
    backup_path TEXT DEFAULT '',
    status TEXT NOT NULL,
    summary_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pdf_vault (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sha TEXT NOT NULL UNIQUE,
    file_path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    order_no TEXT DEFAULT '',
    customer_name TEXT DEFAULT '',
    order_date TEXT DEFAULT '',
    firm TEXT DEFAULT '',
    doc_type TEXT DEFAULT 'JOB_CARD',
    glass_summary TEXT DEFAULT '',
    total_qty INTEGER DEFAULT 0,
    total_sqft REAL DEFAULT 0.0,
    pieces_count INTEGER DEFAULT 0,
    has_sizes INTEGER DEFAULT 0,
    sections_json TEXT DEFAULT '[]',
    source TEXT DEFAULT '',
    added_to_cutting INTEGER DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- ============================================================
-- NEW GLASSPULSE v2.0 PRO TABLES (PILLARS A, B, C, D)
-- ============================================================

CREATE TABLE IF NOT EXISTS glass_catalog (
    code TEXT PRIMARY KEY,
    family TEXT NOT NULL,
    display_name TEXT NOT NULL,
    thickness_mm REAL NOT NULL,
    is_directional INTEGER DEFAULT 0,
    default_rate_sqft REAL DEFAULT 0.0,
    standard_sheet_size TEXT DEFAULT '2440x1830'
);

CREATE TABLE IF NOT EXISTS remnants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    remnant_code TEXT NOT NULL UNIQUE,
    glass_name TEXT NOT NULL,
    thickness_mm REAL NOT NULL,
    batch_code TEXT DEFAULT '',
    width_mm REAL NOT NULL,
    height_mm REAL NOT NULL,
    sqft REAL NOT NULL,
    rack_code TEXT DEFAULT 'Offcut Stand 1',
    parent_cut_plan_id INTEGER,
    status TEXT NOT NULL DEFAULT 'AVAILABLE', -- AVAILABLE | USED | SCRAPPED
    notes TEXT DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS cut_plans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    plan_code TEXT NOT NULL UNIQUE,
    glass_name TEXT NOT NULL,
    thickness_mm REAL NOT NULL,
    sheet_mode TEXT NOT NULL, -- 2_stage | 3_stage
    kerf_mm REAL DEFAULT 2.0,
    trim_mm REAL DEFAULT 10.0,
    sheets_used INTEGER DEFAULT 0,
    remnants_reused INTEGER DEFAULT 0,
    remnants_created INTEGER DEFAULT 0,
    yield_pct REAL DEFAULT 0.0,
    waste_pct REAL DEFAULT 0.0,
    status TEXT NOT NULL DEFAULT 'DRAFT', -- DRAFT | CONFIRMED | UNDONE
    plan_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    confirmed_at TEXT DEFAULT ''
);

CREATE TABLE IF NOT EXISTS breakage_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id INTEGER NOT NULL,
    piece_id INTEGER,
    order_no TEXT DEFAULT '',
    customer_name TEXT DEFAULT '',
    glass_name TEXT NOT NULL,
    thickness_mm REAL DEFAULT 0.0,
    width_mm REAL DEFAULT 0.0,
    height_mm REAL DEFAULT 0.0,
    qty INTEGER NOT NULL DEFAULT 1,
    sqft REAL NOT NULL DEFAULT 0.0,
    stage_when_broken TEXT DEFAULT '',
    reason TEXT DEFAULT '',
    remake_order_id INTEGER,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS party_rate_cards (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    customer_name TEXT NOT NULL,
    glass_name TEXT NOT NULL,
    rate_per_sqft REAL NOT NULL,
    edgework_rate_rft REAL DEFAULT 0.0,
    updated_at TEXT NOT NULL,
    UNIQUE(customer_name, glass_name)
);

CREATE TABLE IF NOT EXISTS quotations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_no TEXT NOT NULL UNIQUE,
    doc_type TEXT NOT NULL DEFAULT 'QUOTATION', -- QUOTATION | PROFORMA | CHALLAN
    customer_name TEXT NOT NULL,
    customer_phone TEXT DEFAULT '',
    customer_gstin TEXT DEFAULT '',
    doc_date TEXT NOT NULL,
    slab_inch REAL DEFAULT 0.0,
    min_billable_sqft REAL DEFAULT 0.0,
    gst_pct REAL DEFAULT 18.0,
    is_igst INTEGER DEFAULT 0,
    transport_charge REAL DEFAULT 0.0,
    subtotal REAL DEFAULT 0.0,
    gst_amount REAL DEFAULT 0.0,
    grand_total REAL DEFAULT 0.0,
    status TEXT DEFAULT 'DRAFT',
    notes TEXT DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS quotation_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    quotation_id INTEGER NOT NULL REFERENCES quotations(id) ON DELETE CASCADE,
    glass_name TEXT NOT NULL,
    height_mm REAL NOT NULL,
    width_mm REAL NOT NULL,
    qty INTEGER NOT NULL,
    rate_per_sqft REAL NOT NULL,
    billable_sqft REAL NOT NULL,
    edgework_rft REAL DEFAULT 0.0,
    polish_spec TEXT DEFAULT '',
    bevel_mm REAL DEFAULT 0.0,
    holes INTEGER DEFAULT 0,
    cutouts INTEGER DEFAULT 0,
    line_total REAL NOT NULL
);

-- ============================================================
-- INDEXES
-- ============================================================
CREATE INDEX IF NOT EXISTS idx_ord_stage ON orders(stage);
CREATE INDEX IF NOT EXISTS idx_ord_stage_date ON orders(stage, order_date);
CREATE INDEX IF NOT EXISTS idx_ord_no ON orders(order_no);
CREATE INDEX IF NOT EXISTS idx_ord_cust ON orders(customer_name);
CREATE INDEX IF NOT EXISTS idx_ord_date ON orders(order_date);
CREATE INDEX IF NOT EXISTS idx_pcs_oid ON order_pieces(order_id);
CREATE INDEX IF NOT EXISTS idx_arch_date ON archive_orders(report_date);
CREATE INDEX IF NOT EXISTS idx_arch_cust ON archive_orders(customer_name);
CREATE INDEX IF NOT EXISTS idx_inv_key ON inventory_items(thickness_mm, item_name, brand);
CREATE INDEX IF NOT EXISTS idx_osh_oid ON order_status_history(order_id);
CREATE INDEX IF NOT EXISTS idx_pj_state ON print_jobs(state, id);
CREATE INDEX IF NOT EXISTS idx_pv_ono ON pdf_vault(order_no);
CREATE INDEX IF NOT EXISTS idx_pv_cust ON pdf_vault(customer_name);
CREATE INDEX IF NOT EXISTS idx_pv_created ON pdf_vault(created_at);
CREATE INDEX IF NOT EXISTS idx_eal_rec ON edit_audit_logs(record_table, record_id);
CREATE INDEX IF NOT EXISTS idx_rem_status ON remnants(status, thickness_mm);
CREATE INDEX IF NOT EXISTS idx_brk_date ON breakage_logs(created_at);
"#;
