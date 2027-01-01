use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderPiece {
    pub id: i64,
    pub order_id: i64,
    pub sr: String,
    pub height_mm: f64,
    pub width_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub piece_type: String,
    pub special: String,
    pub polish: String,
    pub bevel_mm: f64,
    pub holes: i64,
    pub cutouts: i64,
    pub frosting: bool,
    pub toughening: bool,
    pub remarks: String,
    pub stage: String,
    pub needs_details: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub order_no: String,
    pub pi_no: String,
    pub customer_name: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub stage: String,
    pub priority: String,
    pub polish: String,
    pub delivery_mode: String,
    pub source: String,
    pub order_date: String,
    pub cut_date: String,
    pub expected_delivery_date: String,
    pub completed_at: String,
    pub amount: f64,
    pub farma_alert: String,
    pub remarks: String,
    pub pdf_path: String,
    pub is_recut: bool,
    pub parent_order_no: String,
    pub created_at: String,
    pub updated_at: String,
    pub pieces: Vec<OrderPiece>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewOrderInput {
    pub order_no: String,
    pub pi_no: String,
    pub customer_name: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub stage: String,
    pub priority: String,
    pub polish: String,
    pub source: String,
    pub order_date: String,
    pub farma_alert: String,
    pub remarks: String,
    pub pdf_path: String,
    pub is_recut: bool,
    pub parent_order_no: String,
    pub pieces: Vec<NewPieceInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewPieceInput {
    pub sr: String,
    pub height_mm: f64,
    pub width_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub piece_type: String,
    pub special: String,
    pub polish: String,
    pub bevel_mm: f64,
    pub holes: i64,
    pub cutouts: i64,
    pub frosting: bool,
    pub toughening: bool,
    pub remarks: String,
    pub needs_details: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateOrderInput {
    pub order_id: i64,
    pub order_no: String,
    pub customer_name: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub stage: String,
    pub priority: String,
    pub polish: String,
    pub farma_alert: String,
    pub remarks: String,
    pub pieces: Vec<NewPieceInput>,
    pub sync_piece_stages: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rack {
    pub id: i64,
    pub rack_code: String,
    pub label: String,
    pub zone: String,
    pub rack_type: String,
    pub max_sheets: i64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    pub id: i64,
    pub brand: String,
    pub category: String,
    pub item_name: String,
    pub thickness_mm: f64,
    pub sheet_size: String,
    pub qty: i64,
    pub unit: String,
    pub min_qty: i64,
    pub rate: f64,
    pub location: String,
    pub rack_code: String,
    pub notes: String,
    pub total_sqft: f64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMovement {
    pub id: i64,
    pub ts: String,
    pub item_id: i64,
    pub item_name: String,
    pub delta: i64,
    pub qty_after: i64,
    pub reason: String,
    pub reference: String,
    pub rack_code: String,
    pub sqft_delta: f64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Remnant {
    pub id: i64,
    pub remnant_code: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub batch_code: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub sqft: f64,
    pub rack_code: String,
    pub parent_cut_plan_id: Option<i64>,
    pub status: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakageLog {
    pub id: i64,
    pub order_id: i64,
    pub piece_id: Option<i64>,
    pub order_no: String,
    pub customer_name: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qty: i64,
    pub sqft: f64,
    pub stage_when_broken: String,
    pub reason: String,
    pub remake_order_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfVaultItem {
    pub id: i64,
    pub sha: String,
    pub file_path: String,
    pub file_name: String,
    pub order_no: String,
    pub customer_name: String,
    pub order_date: String,
    pub firm: String,
    pub doc_type: String,
    pub glass_summary: String,
    pub total_qty: i64,
    pub total_sqft: f64,
    pub pieces_count: i64,
    pub has_sizes: bool,
    pub sections_json: String,
    pub source: String,
    pub added_to_cutting: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Customer {
    pub id: i64,
    pub canonical_name: String,
    pub phone: String,
    pub gstin: String,
    pub address: String,
    pub is_vip_dealer: bool,
    pub notes: String,
    pub order_count: i64,
    pub total_sqft: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyRateCard {
    pub id: i64,
    pub customer_name: String,
    pub glass_name: String,
    pub rate_per_sqft: f64,
    pub edgework_rate_rft: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardKpis {
    pub pending_orders: i64,
    pub pending_sqft: f64,
    pub processing_orders: i64,
    pub ready_orders: i64,
    pub closed_orders: i64,
    pub today_cut_sqft: f64,
    pub today_cut_pcs: i64,
    pub avg_yield_pct: f64,
    pub low_stock_items: i64,
    pub out_of_stock_items: i64,
    pub breakage_rate_pct: f64,
    pub available_remnants: i64,
    pub unread_notifications: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub changed_at: String,
    pub record_table: String,
    pub record_id: i64,
    pub order_no: String,
    pub field_name: String,
    pub old_value: String,
    pub new_value: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: i64,
    pub created_at: String,
    pub severity: String,
    pub title: String,
    pub body: String,
    pub is_read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSearchHit {
    pub kind: String, // "order" | "inventory" | "remnant" | "rack" | "customer" | "pdf"
    pub id: i64,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkOrder {
    pub id: i64,
    pub doc_no: String,
    pub wo_date: String,
    pub vehicle: String,
    pub driver: String,
    pub going_pcs: i64,
    pub held_pcs: i64,
    pub pdf_path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelImportSummary {
    pub file_name: String,
    pub orders_added: usize,
    pub orders_skipped_dup: usize,
    pub stock_upserted: usize,
    pub warnings: Vec<String>,
}
