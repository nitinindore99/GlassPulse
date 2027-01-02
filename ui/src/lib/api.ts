import type {
  AppConfig,
  AutoCaptureResult,
  AutoFillSizesResult,
  BackupInfo,
  CaptureDirsInfo,
  Customer,
  CutPlanResult,
  DashboardKpis,
  ExcelImportSummary,
  InventoryItem,
  LowStockAlert,
  MasterGlassMatch,
  Order,
  ParsedDocument,
  PdfVaultItem,
  QuickCalcCommand,
  RackUtilization,
  ReleaseInfo,
  Remnant,
  WorkOrder,
} from './types';

// Detect native Tauri v2 WebView2 runtime
export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  throw new Error(`Tauri IPC unavailable for ${cmd}`);
}

export async function pickOpenFile(filters: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const sel = await open({ multiple: false, filters });
  return typeof sel === 'string' ? sel : null;
}

export async function pickFolder(): Promise<string | null> {
  if (!isTauri()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const sel = await open({ directory: true, multiple: false });
  return typeof sel === 'string' ? sel : null;
}

export async function pickSaveFile(defaultPath: string, filters: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!isTauri()) return null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const sel = await save({ defaultPath, filters });
  return typeof sel === 'string' ? sel : null;
}

export const api = {
  getConfig: () => call<AppConfig>('get_config'),
  saveConfig: (cfg: AppConfig) => call<void>('save_config', { cfg }),
  getDashboardKpis: () => call<DashboardKpis>('get_dashboard_kpis'),
  listOrders: (includeClosed = true, includePieces = true) =>
    call<Order[]>('list_orders', { includeClosed, includePieces }),
  addOrder: (input: unknown) => call<number>('add_order', { input }),
  updateOrderFull: (input: unknown) => call<void>('update_order_full', { input }),
  updateOrdersStage: (orderIds: number[], newStage: string, syncPieces = true, remarks = '') =>
    call<number>('update_orders_stage', { orderIds, newStage, syncPieces, remarks }),
  deleteOrders: (orderIds: number[]) => call<number>('delete_orders', { orderIds }),
  logBreakage: (
    orderId: number,
    pieceId: number | null,
    widthMm: number,
    heightMm: number,
    qty: number,
    reason: string,
    createRemakeOrder: boolean
  ) =>
    call<[number, number | null]>('log_breakage_and_remake', {
      orderId,
      pieceId,
      widthMm,
      heightMm,
      qty,
      reason,
      createRemakeOrder,
    }),
  listInventory: () => call<InventoryItem[]>('list_inventory'),
  upsertInventoryItem: (item: InventoryItem) => call<number>('upsert_inventory_item', { item }),
  adjustInventory: (itemId: number, delta: number, reason: string, reference: string, notes: string) =>
    call<number>('adjust_inventory', { itemId, delta, reason, reference, notes }),
  getRackUtilization: () => call<RackUtilization[]>('get_rack_utilization'),
  getLowStockAlerts: () => call<LowStockAlert[]>('get_low_stock_alerts'),
  listRemnants: (availableOnly = true) => call<Remnant[]>('list_remnants', { availableOnly }),
  addRemnant: (args: {
    glassName: string;
    thicknessMm: number;
    batchCode: string;
    widthMm: number;
    heightMm: number;
    rackCode: string;
    notes: string;
  }) => call<Remnant>('add_remnant', args),
  runOptimizer: (args: {
    glassName: string;
    thicknessMm: number;
    requests: unknown[];
    stockSheets: unknown[];
    settings: unknown;
  }) => call<CutPlanResult>('run_2d_optimizer', args),
  confirmCutPlan: (plan: CutPlanResult, remnantRack: string) =>
    call<number>('confirm_2d_cut_plan', { plan, remnantRack }),
  listCustomers: () => call<Customer[]>('list_customers'),
  generateQrSvg: (payload: string, sizePx = 150) =>
    call<string>('generate_qr_sticker_svg', { payload, sizePx }),
  quickCommandParse: (raw: string) => call<QuickCalcCommand | null>('quick_command_parse', { raw }),
  whatsappOrderText: (order: Order) => call<string>('whatsapp_order_text', { order }),
  listBackups: () => call<BackupInfo[]>('list_backups'),
  createBackupNow: (tag = 'manual') => call<string>('create_backup_now', { tag }),
  restoreBackup: (path: string) => call<void>('restore_backup_file', { path }),
  integrityCheck: () => call<string>('db_integrity_check'),
  migrateLegacyDb: (legacyDbPath: string) =>
    call<unknown>('migrate_legacy_nitomation_db', { legacyDbPath }),
  checkUpdate: () => call<ReleaseInfo>('check_github_update'),
  downloadAndVerifyUpdate: (downloadUrl: string) =>
    call<string>('download_and_verify_update', { downloadUrl }),
  exportOrdersCsv: (dest: string, includeClosed = true) =>
    call<void>('export_orders_csv_cmd', { dest, includeClosed }),
  exportOrdersXlsx: (dest: string, includeClosed = true) =>
    call<void>('export_orders_xlsx_cmd', { dest, includeClosed }),
  exportInventoryXlsx: (dest: string) => call<void>('export_inventory_xlsx_cmd', { dest }),
  exportCutPlanPdf: (plan: CutPlanResult, dest: string) =>
    call<void>('export_cut_plan_pdf_cmd', { plan, dest }),
  listPdfVault: (query = '', limit = 200) =>
    call<PdfVaultItem[]>('list_pdf_vault', { query, limit }),
  savePdfToVault: (filePath: string, doc: ParsedDocument, source: string, addedToCutting: boolean) =>
    call<number>('save_pdf_to_vault', { filePath, doc, source, addedToCutting }),
  parseExcelFile: (path: string) => call<unknown>('parse_excel_file', { path }),
  importExcelIntoDb: (path: string) => call<ExcelImportSummary>('import_excel_into_db', { path }),
  parsePdfFile: (path: string, manualMode = false) =>
    call<ParsedDocument>('parse_pdf_file', { path, manualMode }),
  listMasterGlassNames: () => call<string[]>('list_master_glass_names'),
  matchGlassName: (rawName: string, thicknessMm: number) =>
    call<MasterGlassMatch>('match_glass_name_cmd', { rawName, thicknessMm }),
  getCaptureDirs: () => call<CaptureDirsInfo>('get_capture_dirs'),
  openPathInOs: (path: string) => call<void>('open_path_in_os', { path }),
  runAutoCaptureNow: (autoFeedOverride?: boolean | null) =>
    call<AutoCaptureResult>('run_auto_capture_now', { autoFeedOverride: autoFeedOverride ?? null }),
  autoFillSizesFromPdfs: (onlyOrderId?: number | null) =>
    call<AutoFillSizesResult>('auto_fill_sizes_from_pdfs', { onlyOrderId: onlyOrderId ?? null }),
  nextWoDocNo: () => call<string>('next_wo_doc_no'),
  listWorkOrders: (limit = 100) => call<WorkOrder[]>('list_work_orders', { limit }),
  createDispatchWorkOrder: (args: {
    orderIds: number[];
    vehicle: string;
    driver: string;
    docNo: string;
    destPdfPath: string;
    markDispatched: boolean;
  }) => call<number>('create_dispatch_work_order', args),
};

// Realistic fallback sample dataset ONLY used when viewing the Vite UI outside Tauri
export const DEMO_ORDERS: Order[] = [
  {
    id: 1,
    order_no: 'JC-2401',
    pi_no: '',
    customer_name: 'Sharma Glass House',
    glass_name: '6MM CLEAR',
    thickness_mm: 6,
    qty: 6,
    sqft: 34.88,
    stage: 'PENDING AT CUTTING',
    priority: 'URGENT',
    polish: 'CEP',
    delivery_mode: '',
    source: 'PDF Vault',
    order_date: '2026-12-31',
    cut_date: '',
    expected_delivery_date: '2027-01-02',
    completed_at: '',
    amount: 3480,
    farma_alert: '',
    remarks: '2 holes on top left',
    pdf_path: '',
    is_recut: false,
    parent_order_no: '',
    created_at: '2026-12-31 09:20:00',
    updated_at: '2026-12-31 09:20:00',
    pieces: [],
  },
  {
    id: 2,
    order_no: 'JC-2402',
    pi_no: '',
    customer_name: 'Verma Interiors',
    glass_name: '5MM GOLD MIRROR',
    thickness_mm: 5,
    qty: 4,
    sqft: 22.15,
    stage: 'AT GOVIND',
    priority: 'NORMAL',
    polish: 'Bevel',
    delivery_mode: '',
    source: 'PDF Vault',
    order_date: '2026-12-30',
    cut_date: '2026-12-31',
    expected_delivery_date: '2027-01-03',
    completed_at: '',
    amount: 4650,
    farma_alert: 'Arch Template',
    remarks: '12mm bevel all edges',
    pdf_path: '',
    is_recut: false,
    parent_order_no: '',
    created_at: '2026-12-30 14:10:00',
    updated_at: '2026-12-31 10:05:00',
    pieces: [],
  },
  {
    id: 3,
    order_no: 'JC-2398-RM',
    pi_no: '',
    customer_name: 'Patel Aluminium',
    glass_name: '5MM MORU FLUTED',
    thickness_mm: 5,
    qty: 1,
    sqft: 7.75,
    stage: 'PENDING AT CUTTING',
    priority: 'REMAKE',
    polish: 'CEP',
    delivery_mode: '',
    source: 'Breakage Remake',
    order_date: '2026-12-31',
    cut_date: '',
    expected_delivery_date: '2027-01-01',
    completed_at: '',
    amount: 0,
    farma_alert: '',
    remarks: 'Breakage remake: vertical grain lock',
    pdf_path: '',
    is_recut: true,
    parent_order_no: 'JC-2398',
    created_at: '2026-12-31 11:00:00',
    updated_at: '2026-12-31 11:00:00',
    pieces: [],
  },
  {
    id: 4,
    order_no: 'JC-2395',
    pi_no: '',
    customer_name: 'Indore Modulars',
    glass_name: '8MM EXTRA CLEAR',
    thickness_mm: 8,
    qty: 3,
    sqft: 18.6,
    stage: 'READY TO DISPATCH',
    priority: 'NORMAL',
    polish: 'CEP',
    delivery_mode: 'Vehicle',
    source: 'Manual Entry',
    order_date: '2026-12-29',
    cut_date: '2026-12-30',
    expected_delivery_date: '2026-12-31',
    completed_at: '',
    amount: 3920,
    farma_alert: '',
    remarks: 'Pack with corner guards',
    pdf_path: '',
    is_recut: false,
    parent_order_no: '',
    created_at: '2026-12-29 12:30:00',
    updated_at: '2026-12-31 08:40:00',
    pieces: [],
  },
];

export const DEMO_INVENTORY: InventoryItem[] = [
  { id: 1, brand: 'MODIGUARD', category: 'Clear Float', item_name: '6MM CLEAR', thickness_mm: 6, sheet_size: '2440x1830', qty: 18, unit: 'Sheets', min_qty: 6, rate: 68, location: 'Main Warehouse', rack_code: 'Rack A-1', notes: '', total_sqft: 865.1, updated_at: '2026-12-31' },
  { id: 2, brand: 'AIS', category: 'Mirror', item_name: '5MM GOLD MIRROR', thickness_mm: 5, sheet_size: '2440x1830', qty: 3, unit: 'Sheets', min_qty: 5, rate: 155, location: 'Main Warehouse', rack_code: 'Rack B-1', notes: 'Low stock', total_sqft: 144.2, updated_at: '2026-12-31' },
  { id: 3, brand: 'SAINT-GOBAIN', category: 'Fluted / Moru', item_name: '5MM MORU FLUTED', thickness_mm: 5, sheet_size: '2440x1830', qty: 9, unit: 'Sheets', min_qty: 4, rate: 165, location: 'Main Warehouse', rack_code: 'Rack C-1', notes: 'Directional grain', total_sqft: 432.5, updated_at: '2026-12-31' },
  { id: 4, brand: 'MODIGUARD', category: 'Extra Clear', item_name: '8MM EXTRA CLEAR', thickness_mm: 8, sheet_size: '2440x1830', qty: 0, unit: 'Sheets', min_qty: 4, rate: 145, location: 'Main Warehouse', rack_code: 'Rack A-1', notes: 'Out of stock', total_sqft: 0, updated_at: '2026-12-31' },
];

export const DEMO_REMNANTS: Remnant[] = [
  { id: 101, remnant_code: 'REM-261231-A8F2', glass_name: '6MM CLEAR', thickness_mm: 6, batch_code: 'B-12', width_mm: 1120, height_mm: 820, sqft: 9.89, rack_code: 'Offcut Stand 1', parent_cut_plan_id: 1, status: 'AVAILABLE', notes: 'Clean edges', created_at: '2026-12-31' },
  { id: 102, remnant_code: 'REM-261230-K3D9', glass_name: '5MM GOLD MIRROR', thickness_mm: 5, batch_code: 'GM-04', width_mm: 940, height_mm: 610, sqft: 6.17, rack_code: 'Offcut Stand 1', parent_cut_plan_id: 2, status: 'AVAILABLE', notes: '', created_at: '2026-12-30' },
];

export const DEMO_CUT_PLAN: CutPlanResult = {
  plan_code: 'CP-261231-DEMO',
  glass_name: '6MM CLEAR',
  thickness_mm: 6,
  stage_mode: '3_stage',
  kerf_mm: 2,
  trim_mm: 10,
  sheets_used: 1,
  remnants_reused: 1,
  remnants_created: 1,
  total_used_sqft: 38.4,
  total_sheet_sqft: 57.95,
  total_offcut_sqft: 14.2,
  total_scrap_sqft: 5.35,
  yield_pct: 84.6,
  waste_pct: 9.2,
  unplaced_count: 0,
  unplaced_ids: [],
  sheets: [
    {
      sheet_index: 1,
      source_kind: 'SHEET',
      source_id: 1,
      source_code: 'CLR-6-A1',
      rack_code: 'Rack A-1',
      sheet_width_mm: 2440,
      sheet_height_mm: 1830,
      trim_mm: 10,
      used_sqft: 38.4,
      sheet_sqft: 48.06,
      offcut_sqft: 7.45,
      scrap_sqft: 2.21,
      yield_pct: 79.9,
      waste_pct: 4.6,
      defect_zones: [{ x_mm: 2150, y_mm: 1550, width_mm: 260, height_mm: 250, label: 'Edge Chip' }],
      placed: [
        { piece_id: 'P1', order_no: 'JC-2401', customer_name: 'Sharma', sr: '1', x_mm: 10, y_mm: 10, width_mm: 1180, height_mm: 860, rotated: false, polish: 'CEP', has_edgework: true, has_bevel: false, holes: 2, cutouts: 0 },
        { piece_id: 'P2', order_no: 'JC-2401', customer_name: 'Sharma', sr: '2', x_mm: 1192, y_mm: 10, width_mm: 1180, height_mm: 860, rotated: false, polish: 'CEP', has_edgework: true, has_bevel: false, holes: 0, cutouts: 0 },
        { piece_id: 'P3', order_no: 'JC-2401', customer_name: 'Sharma', sr: '3', x_mm: 10, y_mm: 872, width_mm: 920, height_mm: 720, rotated: true, polish: 'RG', has_edgework: true, has_bevel: true, holes: 0, cutouts: 1 },
        { piece_id: 'P4', order_no: 'JC-2401', customer_name: 'Sharma', sr: '4', x_mm: 932, y_mm: 872, width_mm: 920, height_mm: 720, rotated: false, polish: 'CEP', has_edgework: true, has_bevel: false, holes: 0, cutouts: 0 },
      ],
      cut_lines: [
        { step: 1, stage: 1, orientation: 'H', x1: 10, y1: 871, x2: 2430, y2: 871 },
        { step: 2, stage: 2, orientation: 'V', x1: 1191, y1: 10, x2: 1191, y2: 870 },
        { step: 3, stage: 1, orientation: 'H', x1: 10, y1: 1593, x2: 2430, y2: 1593 },
        { step: 4, stage: 2, orientation: 'V', x1: 931, y1: 872, x2: 931, y2: 1592 },
        { step: 5, stage: 2, orientation: 'V', x1: 1853, y1: 872, x2: 1853, y2: 1592 },
      ],
      offcuts: [
        { x_mm: 1854, y_mm: 872, width_mm: 576, height_mm: 720, sqft: 4.46, kind: 'OFFCUT', label: '576×720mm' },
      ],
      waste_rects: [],
    },
  ],
};
