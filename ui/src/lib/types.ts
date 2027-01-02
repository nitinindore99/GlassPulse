export interface OrderPiece {
  id: number;
  order_id: number;
  sr: string;
  height_mm: number;
  width_mm: number;
  qty: number;
  sqft: number;
  piece_type: string;
  special: string;
  polish: string;
  bevel_mm: number;
  holes: number;
  cutouts: number;
  frosting: boolean;
  toughening: boolean;
  remarks: string;
  stage: string;
  needs_details: boolean;
}

export interface Order {
  id: number;
  order_no: string;
  pi_no: string;
  customer_name: string;
  glass_name: string;
  thickness_mm: number;
  qty: number;
  sqft: number;
  stage: string;
  priority: string;
  polish: string;
  delivery_mode: string;
  source: string;
  order_date: string;
  cut_date: string;
  expected_delivery_date: string;
  completed_at: string;
  amount: number;
  farma_alert: string;
  remarks: string;
  pdf_path: string;
  is_recut: boolean;
  parent_order_no: string;
  created_at: string;
  updated_at: string;
  pieces: OrderPiece[];
}

export interface InventoryItem {
  id: number;
  brand: string;
  category: string;
  item_name: string;
  thickness_mm: number;
  sheet_size: string;
  qty: number;
  unit: string;
  min_qty: number;
  rate: number;
  location: string;
  rack_code: string;
  notes: string;
  total_sqft: number;
  updated_at: string;
}

export interface Remnant {
  id: number;
  remnant_code: string;
  glass_name: string;
  thickness_mm: number;
  batch_code: string;
  width_mm: number;
  height_mm: number;
  sqft: number;
  rack_code: string;
  parent_cut_plan_id: number | null;
  status: string;
  notes: string;
  created_at: string;
}

export interface RackUtilization {
  rack_code: string;
  label: string;
  zone: string;
  rack_type: string;
  sheet_count: number;
  remnant_count: number;
  max_sheets: number;
  fill_pct: number;
  total_sqft: number;
}

export interface LowStockAlert {
  item_id: number;
  item_name: string;
  brand: string;
  rack_code: string;
  qty: number;
  min_qty: number;
  severity: string;
  suggested_reorder_qty: number;
}

export interface DashboardKpis {
  pending_orders: number;
  pending_sqft: number;
  processing_orders: number;
  ready_orders: number;
  closed_orders: number;
  today_cut_sqft: number;
  today_cut_pcs: number;
  avg_yield_pct: number;
  low_stock_items: number;
  out_of_stock_items: number;
  breakage_rate_pct: number;
  available_remnants: number;
  unread_notifications: number;
}

export interface PlacedPiece {
  piece_id: string;
  order_no: string;
  customer_name: string;
  sr: string;
  x_mm: number;
  y_mm: number;
  width_mm: number;
  height_mm: number;
  rotated: boolean;
  polish: string;
  has_edgework: boolean;
  has_bevel: boolean;
  holes: number;
  cutouts: number;
}

export interface GuillotineCutLine {
  step: number;
  stage: number;
  orientation: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface RectZone {
  x_mm: number;
  y_mm: number;
  width_mm: number;
  height_mm: number;
  sqft: number;
  kind: string;
  label: string;
}

export interface DefectZone {
  x_mm: number;
  y_mm: number;
  width_mm: number;
  height_mm: number;
  label: string;
}

export interface SheetLayout {
  sheet_index: number;
  source_kind: string;
  source_id: number | null;
  source_code: string;
  rack_code: string;
  sheet_width_mm: number;
  sheet_height_mm: number;
  trim_mm: number;
  placed: PlacedPiece[];
  cut_lines: GuillotineCutLine[];
  offcuts: RectZone[];
  waste_rects: RectZone[];
  defect_zones: DefectZone[];
  used_sqft: number;
  sheet_sqft: number;
  offcut_sqft: number;
  scrap_sqft: number;
  yield_pct: number;
  waste_pct: number;
}

export interface CutPlanResult {
  plan_code: string;
  glass_name: string;
  thickness_mm: number;
  stage_mode: string;
  kerf_mm: number;
  trim_mm: number;
  sheets: SheetLayout[];
  unplaced_count: number;
  unplaced_ids: string[];
  sheets_used: number;
  remnants_reused: number;
  remnants_created: number;
  total_used_sqft: number;
  total_sheet_sqft: number;
  total_offcut_sqft: number;
  total_scrap_sqft: number;
  yield_pct: number;
  waste_pct: number;
}

export interface AppConfig {
  theme: string;
  language: string;
  sidebar_collapsed: boolean;
  pdf_vault_dir: string;
  modern_wo_dir: string;
  working_excel_path: string;
  watch_folders: string[];
  printer_name: string;
  default_print_copies: number;
  capture_enabled: boolean;
  capture_auto_add: boolean;
  capture_forward_print: boolean;
  capture_default_ok: boolean;
  auto_print_on_stock_ok: boolean;
  warn_before_print_if_no_stock: boolean;
  start_with_windows: boolean;
  start_minimized: boolean;
  minimize_to_tray: boolean;
  self_cut_exclusions: string;
  always_cut_here_keywords: string;
  apply_exclusions_to_all_firms: boolean;
  directional_keywords: string;
  wo_print_copies: number;
  default_wo_doc_no: number;
  default_vehicle: string;
  default_driver: string;
  vehicles_list: string[];
  drivers_list: string[];
  scan_max_age_days: number;
  scan_min_match_pct: number;
  overdue_hours_threshold: number;
  low_stock_threshold: number;
  inactive_party_days: number;
  opt_kerf_mm: number;
  opt_trim_mm: number;
  opt_polish_margin_mm: number;
  opt_effort_mode: string;
  opt_cut_stage_mode: string;
  min_offcut_mm: number;
  remnant_default_rack: string;
  shop_name: string;
  shop_phone: string;
  shop_gstin: string;
  shop_address: string;
  billing_slab_inch: number;
  min_billable_sqft: number;
  default_gst_pct: number;
  default_edgework_rate_rft: number;
  default_bevel_rate_rft: number;
  default_hole_rate: number;
  default_cutout_rate: number;
  pin_lock_enabled: boolean;
  pin_hash: string;
  auto_backup_on_exit: boolean;
  auto_backup_keep: number;
  last_migration_ts: string;
  github_repo: string;
  auto_check_updates: boolean;
  integrations_enabled: boolean;
  gemini_api_key: string;
  gemini_model: string;
  gmail_email: string;
  gmail_app_password: string;
  gmail_folder: string;
  gmail_recipient_filter: string;
  gmail_days: number;
  gmail_smart_name_filter: boolean;
  mobile_sync_enabled: boolean;
  mobile_wifi_port: number;
  mobile_sync_email: string;
  mobile_sync_key: string;
  mobile_gdrive_url: string;
  mobile_gdrive_interval_min: number;
  mobile_gdrive_local_dir: string;
}

export interface BackupInfo {
  file_name: string;
  path: string;
  size_bytes: number;
  created_at: string;
}

export interface Customer {
  id: number;
  canonical_name: string;
  phone: string;
  gstin: string;
  address: string;
  is_vip_dealer: boolean;
  notes: string;
  order_count: number;
  total_sqft: number;
}

export interface ReleaseInfo {
  tag_name: string;
  version: string;
  release_notes: string;
  published_at: string;
  is_newer: boolean;
  asset_name: string;
  download_url: string;
  asset_size_bytes: number;
}

export interface QuickCalcCommand {
  glass_label: string;
  thickness_mm: number;
  width_mm: number;
  height_mm: number;
  qty: number;
  sqft_total: number;
}

export interface ParsedPiece {
  sr: string;
  height_mm: number;
  width_mm: number;
  qty: number;
  sqft: number;
  polish: string;
  holes: number;
  cutouts: number;
  remarks: string;
}

export interface ParsedGlassSection {
  glass_name: string;
  normalized_label: string;
  thickness_mm: number;
  polish: string;
  total_qty: number;
  total_sqft: number;
  farma_alert: string;
  cut_here_default: boolean;
  cut_here_reason: string;
  stock_matched_qty: number;
  pieces: ParsedPiece[];
}

export interface ParsedDocument {
  doc_type: string;
  blocked_reason: string;
  order_no: string;
  customer_name: string;
  order_date: string;
  firm: string;
  glass_summary: string;
  total_qty: number;
  total_sqft: number;
  sections: ParsedGlassSection[];
}

export interface PdfVaultItem {
  id: number;
  sha: string;
  file_path: string;
  file_name: string;
  order_no: string;
  customer_name: string;
  order_date: string;
  firm: string;
  doc_type: string;
  glass_summary: string;
  total_qty: number;
  total_sqft: number;
  pieces_count: number;
  has_sizes: boolean;
  sections_json: string;
  source: string;
  added_to_cutting: boolean;
  created_at: string;
}

export interface WorkOrder {
  id: number;
  doc_no: string;
  wo_date: string;
  vehicle: string;
  driver: string;
  going_pcs: number;
  held_pcs: number;
  pdf_path: string;
  created_at: string;
}

export interface ExcelImportSummary {
  file_name: string;
  orders_added: number;
  orders_skipped_dup: number;
  stock_upserted: number;
  warnings: string[];
}

export interface MasterGlassMatch {
  matched_name: string | null;
  confidence: number;
  suggestions: string[];
}

export interface CaptureDirsInfo {
  print_capture_dir: string;
  backup_dir: string;
}

export interface CapturedPdfItem {
  file_name: string;
  backup_path: string;
  order_no: string;
  customer_name: string;
  total_qty: number;
  total_sqft: number;
  added_to_cutting: boolean;
}

export interface AutoCaptureResult {
  scanned_files: number;
  newly_captured: CapturedPdfItem[];
  skipped_existing: number;
  skipped_blocked: number;
  errors: string[];
}

export interface AutoFillSizesResult {
  folders_scanned: number;
  pdfs_scanned: number;
  orders_checked: number;
  orders_filled: number;
  total_pieces_added: number;
  details: string[];
}

