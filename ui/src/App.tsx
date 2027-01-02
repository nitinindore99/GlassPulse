import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  LayoutDashboard,
  FileText,
  Layers,
  Truck,
  Scissors,
  Boxes,
  BarChart3,
  DatabaseBackup,
  Settings,
  Search,
  Sun,
  Moon,
  Languages,
  Plus,
  Copy,
  AlertTriangle,
  Download,
  RefreshCw,
  CheckCircle2,
  Printer,
  PanelLeftClose,
  PanelLeftOpen,
  QrCode,
  ArrowUpDown,
  Lock,
  Pencil,
  Trash2,
  ChevronDown,
  ChevronRight,
  MoreVertical,
  FolderSearch,
} from 'lucide-react';
import { STRINGS, type Lang } from './i18n/strings';
import { api, DEMO_CUT_PLAN, DEMO_INVENTORY, DEMO_ORDERS, DEMO_REMNANTS, isTauri, pickOpenFile, pickSaveFile } from './lib/api';
import type {
  AppConfig,
  BackupInfo,
  CutPlanResult,
  InventoryItem,
  Order,
  ReleaseInfo,
  Remnant,
} from './lib/types';
import { CuttingMapSvg } from './components/CuttingMapSvg';
import { GreenBarChart, TrendLineSvg } from './components/MiniCharts';
import { EditOrderModal, type EditOrderPayload } from './components/EditOrderModal';
import { OrderContextMenu } from './components/OrderContextMenu';
import { PdfVaultScreen } from './screens/PdfVaultScreen';
import { WorkOrderScreen } from './screens/WorkOrderScreen';
import { AnalyticsScreen } from './screens/AnalyticsScreen';

type Route =
  | 'dashboard'
  | 'pdf_vault'
  | 'orders'
  | 'wo'
  | 'optimizer'
  | 'inventory'
  | 'analytics'
  | 'recovery'
  | 'settings';

type StageGroup = 'ALL' | 'PENDING' | 'PROCESSING' | 'READY' | 'CLOSED';

const LOCKED_SHOP_NAME = 'GlassPulse Glass Studio';
const LOCKED_GITHUB_REPO = 'nitinindore99/GlassPulse';
const LOCKED_DEVELOPER_INFO = 'Nithin Rajput | nitinindore99@gmail.com | +91 97531 10099';

const PENDING_STAGES = ['PENDING AT CUTTING'] as const;
const PROCESSING_STAGES = [
  'AT GOVIND',
  'AT SHANKAR',
  'AT GAFFAR',
  'AT SOURABH',
  'AT LAVKUSH',
  'CUTTING DONE',
] as const;
const READY_STAGES = [
  'READY TO DISPATCH',
  'READY TO PICKUP',
  'READY TO SEND PLANT',
] as const;
const CLOSED_STAGES = [
  'DELIVERED',
  'DISPATCHED',
  'SENT TO PLANT',
  'ORDER REJECTED',
] as const;

const ALL_STAGES: { key: string; group: Exclude<StageGroup, 'ALL'>; labelHi: string; labelEn: string }[] = [
  { key: 'PENDING AT CUTTING', group: 'PENDING', labelHi: 'कटिंग पेंडिंग', labelEn: 'Pending at Cutting' },
  { key: 'AT GOVIND', group: 'PROCESSING', labelHi: 'गोविंद के पास', labelEn: 'At Govind' },
  { key: 'AT SHANKAR', group: 'PROCESSING', labelHi: 'शंकर के पास', labelEn: 'At Shankar' },
  { key: 'AT GAFFAR', group: 'PROCESSING', labelHi: 'गफ्फार के पास', labelEn: 'At Gaffar' },
  { key: 'AT SOURABH', group: 'PROCESSING', labelHi: 'सौरभ के पास', labelEn: 'At Sourabh' },
  { key: 'AT LAVKUSH', group: 'PROCESSING', labelHi: 'लवकुश के पास', labelEn: 'At Lavkush' },
  { key: 'CUTTING DONE', group: 'PROCESSING', labelHi: 'कटिंग पूरी', labelEn: 'Cutting Done' },
  { key: 'READY TO DISPATCH', group: 'READY', labelHi: 'डिस्पैच के लिए तैयार', labelEn: 'Ready to Dispatch' },
  { key: 'READY TO PICKUP', group: 'READY', labelHi: 'पिकअप के लिए तैयार', labelEn: 'Ready to Pickup' },
  { key: 'READY TO SEND PLANT', group: 'READY', labelHi: 'प्लांट भेजने को तैयार', labelEn: 'Ready to Send Plant' },
  { key: 'DELIVERED', group: 'CLOSED', labelHi: 'डिलीवर हो गया', labelEn: 'Delivered' },
  { key: 'DISPATCHED', group: 'CLOSED', labelHi: 'डिस्पैच हो गया', labelEn: 'Dispatched' },
  { key: 'SENT TO PLANT', group: 'CLOSED', labelHi: 'प्लांट भेजा गया', labelEn: 'Sent to Plant' },
  { key: 'ORDER REJECTED', group: 'CLOSED', labelHi: 'ऑर्डर रिजेक्ट', labelEn: 'Order Rejected' },
];

function getStageGroup(stage: string): Exclude<StageGroup, 'ALL'> {
  const s = stage.trim().toUpperCase();
  if ((PROCESSING_STAGES as readonly string[]).includes(s)) return 'PROCESSING';
  if ((READY_STAGES as readonly string[]).includes(s)) return 'READY';
  if ((CLOSED_STAGES as readonly string[]).includes(s)) return 'CLOSED';
  return 'PENDING';
}

function formatOrderDate(raw: string): string {
  const s = (raw || '').trim();
  if (!s) return '-';
  if (/^\d{5}(\.\d+)?$/.test(s)) {
    const n = Math.floor(parseFloat(s));
    if (n >= 30000 && n <= 70000) {
      const ms = Date.UTC(1899, 11, 30) + n * 86400000;
      const d = new Date(ms);
      if (!Number.isNaN(d.getTime())) {
        return d.toISOString().slice(0, 10);
      }
    }
  }
  return s;
}

export default function App() {
  const [route, setRoute] = useState<Route>('dashboard');
  const [collapsed, setCollapsed] = useState(false);
  const [theme, setTheme] = useState<'light' | 'dark'>(() => {
    try {
      return localStorage.getItem('gp-theme') === 'dark' ? 'dark' : 'light';
    } catch {
      return 'light';
    }
  });
  const [lang, setLang] = useState<Lang>('hi');
  const [searchText, setSearchText] = useState('');
  const [toast, setToast] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const [orders, setOrders] = useState<Order[]>(DEMO_ORDERS);
  const [inventory, setInventory] = useState<InventoryItem[]>(DEMO_INVENTORY);
  const [remnants, setRemnants] = useState<Remnant[]>(DEMO_REMNANTS);
  const [cutPlan, setCutPlan] = useState<CutPlanResult>(DEMO_CUT_PLAN);
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [updateInfo, setUpdateInfo] = useState<ReleaseInfo | null>(null);
  const [cfg, setCfg] = useState<AppConfig | null>(null);
  const [liveConnected, setLiveConnected] = useState(false);

  // Orders view state (all 14 Nitomation stages preserved!)
  const [orderView, setOrderView] = useState<'table' | 'kanban'>('table');
  const [stageGroupFilter, setStageGroupFilter] = useState<StageGroup>('ALL');
  const [subStageFilter, setSubStageFilter] = useState<string>('ALL');
  const [selectedOrderIds, setSelectedOrderIds] = useState<number[]>([]);
  const [bulkStage, setBulkStage] = useState<string>('CUTTING DONE');
  const [sortCol, setSortCol] = useState<'order_no' | 'customer_name' | 'sqft' | 'qty'>('order_no');
  const [sortAsc, setSortAsc] = useState(false);

  // Optimizer controls
  const [optGlass, setOptGlass] = useState('6MM CLEAR');
  const [optStageMode, setOptStageMode] = useState<'2_stage' | '3_stage'>('3_stage');
  const [optEffort, setOptEffort] = useState<'fast' | 'balanced' | 'max_yield'>('balanced');
  const [optKerf, setOptKerf] = useState(2);
  const [optTrim, setOptTrim] = useState(10);
  const [optRemnantFirst, setOptRemnantFirst] = useState(true);
  const [monoPrint, setMonoPrint] = useState(false);
  const [activeSheetIdx, setActiveSheetIdx] = useState(0);

  // Inventory tabs & QR modal
  const [invTab, setInvTab] = useState<'stock' | 'remnants' | 'racks' | 'alerts'>('stock');
  const [qrSvg, setQrSvg] = useState<string | null>(null);
  const [qrLabel, setQrLabel] = useState('');

  // Quick new order modal
  const [showNewOrder, setShowNewOrder] = useState(false);
  const [noOrderNo, setNoOrderNo] = useState('');
  const [noParty, setNoParty] = useState('');
  const [noGlass, setNoGlass] = useState('6MM CLEAR');
  const [noQty, setNoQty] = useState(2);
  const [noSqft, setNoSqft] = useState(12);

  // Full order edit modal (available on EVERY stage)
  const [editingOrder, setEditingOrder] = useState<Order | null>(null);
  const [orderEditBusy, setOrderEditBusy] = useState(false);
  const [expandedOrderIds, setExpandedOrderIds] = useState<number[]>([]);
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; order: Order } | null>(null);
  const [deleteConfirm, setDeleteConfirm] = useState<{ ids: number[]; label?: string } | null>(null);
  const [updatingBusy, setUpdatingBusy] = useState(false);
  const [autoFillBusy, setAutoFillBusy] = useState(false);

  // Recovery legacy migration path
  const [legacyPath, setLegacyPath] = useState('');

  const t = (key: string) => STRINGS[lang][key] ?? key;

  const notify = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  };

  // Sync theme to document meta + CSS tokens
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    const meta = document.querySelector('meta[name="color-scheme"]');
    if (meta) meta.setAttribute('content', theme);
    try {
      localStorage.setItem('gp-theme', theme);
    } catch {
      /* ignore */
    }
  }, [theme]);

  // Global keyboard shortcuts (Ctrl+K, Ctrl+B, Esc)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        searchRef.current?.focus();
      } else if (e.key === 'Escape') {
        setShowNewOrder(false);
        setEditingOrder(null);
        setCtxMenu(null);
        setDeleteConfirm(null);
        setQrSvg(null);
      } else if (e.ctrlKey && e.key === 'b') {
        e.preventDefault();
        setCollapsed((c) => !c);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  // Load real data from Rust Tauri backend when running inside GlassPulse.exe
  const reloadAll = async () => {
    if (!isTauri()) return;
    try {
      const [ords, inv, rems, bks, loadedCfg] = await Promise.all([
        api.listOrders(true, true),
        api.listInventory(),
        api.listRemnants(true),
        api.listBackups(),
        api.getConfig(),
      ]);
      setOrders(ords);
      setInventory(inv);
      setRemnants(rems);
      setBackups(bks);
      setCfg(loadedCfg);
      setLang(loadedCfg.language === 'en-IN' ? 'en-IN' : 'hi');
      setTheme(loadedCfg.theme === 'dark' ? 'dark' : 'light');
      setOptKerf(loadedCfg.opt_kerf_mm);
      setOptTrim(loadedCfg.opt_trim_mm);
      setLiveConnected(true);
    } catch (e) {
      notify(String(e));
    }
  };

  useEffect(() => {
    reloadAll();
    if (!isTauri()) return;
    let unlisten: (() => void) | null = null;
    (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen<{ newly_captured?: { order_no?: string; file_name?: string; added_to_cutting?: boolean }[] }>(
          'glasspulse://pdf-captured',
          (ev) => {
            const items = ev.payload?.newly_captured ?? [];
            if (items.length > 0) {
              const first = items[0];
              const lbl = first.order_no ? `#${first.order_no}` : first.file_name || 'PDF';
              notify(
                `Auto-Captured ${items.length} PDF (${lbl})${first.added_to_cutting ? ' → Cutting Queue' : ' → Ready for Review'}`
              );
              reloadAll();
            }
          }
        );
      } catch {
        /* ignore */
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Derived KPIs & filtered/sorted orders (stable IDs, zero row-index bugs!)
  const pendingOrders = orders.filter((o) => o.stage === 'PENDING AT CUTTING');
  const todayCutSqft = orders.filter((o) => o.cut_date).reduce((s, o) => s + o.sqft, 0);
  const lowStockList = inventory.filter((i) => i.qty <= i.min_qty);
  const breakageCount = orders.filter((o) => o.is_recut || o.priority === 'REMAKE').length;
  const breakageRate = orders.length ? ((breakageCount / orders.length) * 100).toFixed(1) : '0.0';

  const stageCounts = useMemo(() => {
    const map: Record<string, number> = {};
    for (const s of ALL_STAGES) map[s.key] = 0;
    for (const o of orders) {
      const k = o.stage.trim().toUpperCase();
      map[k] = (map[k] ?? 0) + 1;
    }
    return map;
  }, [orders]);

  const groupCounts = useMemo(
    () => ({
      ALL: orders.length,
      PENDING: orders.filter((o) => getStageGroup(o.stage) === 'PENDING').length,
      PROCESSING: orders.filter((o) => getStageGroup(o.stage) === 'PROCESSING').length,
      READY: orders.filter((o) => getStageGroup(o.stage) === 'READY').length,
      CLOSED: orders.filter((o) => getStageGroup(o.stage) === 'CLOSED').length,
    }),
    [orders]
  );

  const filteredOrders = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    const list = orders.filter((o) => {
      const matchText =
        !q ||
        o.order_no.toLowerCase().includes(q) ||
        o.customer_name.toLowerCase().includes(q) ||
        o.glass_name.toLowerCase().includes(q) ||
        o.stage.toLowerCase().includes(q);
      const matchGroup = stageGroupFilter === 'ALL' || getStageGroup(o.stage) === stageGroupFilter;
      const matchSub =
        subStageFilter === 'ALL' || o.stage.trim().toUpperCase() === subStageFilter;
      return matchText && matchGroup && matchSub;
    });
    const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
    return [...list].sort((a, b) => {
      const mul = sortAsc ? 1 : -1;
      if (sortCol === 'sqft' || sortCol === 'qty') return mul * (a[sortCol] - b[sortCol]);
      return mul * collator.compare(a[sortCol], b[sortCol]);
    });
  }, [orders, searchText, stageGroupFilter, subStageFilter, sortCol, sortAsc]);

  const handleMoveStage = async (orderIds: number[], newStage: string) => {
    if (orderIds.length === 0) return;
    if (isTauri()) {
      await api.updateOrdersStage(orderIds, newStage, true, 'Moved from Orders UI');
      await reloadAll();
    } else {
      const today = new Date().toISOString().slice(0, 10);
      const isPostCut = newStage !== 'PENDING AT CUTTING';
      setOrders((prev) =>
        prev.map((o) =>
          orderIds.includes(o.id)
            ? { ...o, stage: newStage, cut_date: o.cut_date || (isPostCut ? today : '') }
            : o
        )
      );
    }
    setSelectedOrderIds((prev) => prev.filter((id) => !orderIds.includes(id)));
    notify(`${orderIds.length} order(s) → ${newStage}`);
  };

  const handleSaveEditedOrder = async (payload: EditOrderPayload) => {
    setOrderEditBusy(true);
    try {
      if (isTauri()) {
        await api.updateOrderFull(payload);
        await reloadAll();
      } else {
        setOrders((prev) =>
          prev.map((o) =>
            o.id === payload.order_id
              ? {
                  ...o,
                  order_no: payload.order_no.toUpperCase(),
                  customer_name: payload.customer_name,
                  glass_name: payload.glass_name,
                  thickness_mm: payload.thickness_mm,
                  qty: payload.qty,
                  sqft: payload.sqft,
                  stage: payload.stage,
                  priority: payload.priority,
                  polish: payload.polish,
                  farma_alert: payload.farma_alert,
                  remarks: payload.remarks,
                  pieces: payload.pieces.map((p, idx) => ({
                    id: Date.now() + idx,
                    order_id: o.id,
                    sr: p.sr,
                    height_mm: p.height_mm,
                    width_mm: p.width_mm,
                    qty: p.qty,
                    sqft: p.sqft,
                    piece_type: p.piece_type,
                    special: p.special,
                    polish: p.polish,
                    bevel_mm: p.bevel_mm,
                    holes: p.holes,
                    cutouts: p.cutouts,
                    frosting: p.frosting,
                    toughening: p.toughening,
                    remarks: p.remarks,
                    stage: payload.sync_piece_stages ? payload.stage : o.stage,
                    needs_details: p.needs_details,
                  })),
                }
              : o
          )
        );
      }
      setEditingOrder(null);
      notify(
        lang === 'hi'
          ? `ऑर्डर #${payload.order_no} सफलतापूर्वक अपडेट हुआ`
          : `Order #${payload.order_no} updated!`
      );
    } catch (e) {
      notify(String(e));
    } finally {
      setOrderEditBusy(false);
    }
  };

  const handleDeleteOrders = async (orderIds: number[], label?: string) => {
    if (orderIds.length === 0) return;
    setDeleteConfirm({ ids: orderIds, label });
  };

  const executeDeleteOrders = async () => {
    if (!deleteConfirm || deleteConfirm.ids.length === 0) return;
    const orderIds = deleteConfirm.ids;
    setDeleteConfirm(null);
    setOrderEditBusy(true);
    try {
      if (isTauri()) {
        await api.deleteOrders(orderIds);
        await reloadAll();
      } else {
        setOrders((prev) => prev.filter((o) => !orderIds.includes(o.id)));
      }
      setSelectedOrderIds((prev) => prev.filter((id) => !orderIds.includes(id)));
      setEditingOrder((cur) => (cur && orderIds.includes(cur.id) ? null : cur));
      notify(
        lang === 'hi'
          ? `${orderIds.length} ऑर्डर डिलीट हो गए`
          : `Deleted ${orderIds.length} order(s)`
      );
    } catch (e) {
      notify(String(e));
    } finally {
      setOrderEditBusy(false);
    }
  };

  const handleQuickSetPriority = async (ord: Order, priority: string) => {
    await handleSaveEditedOrder({
      order_id: ord.id,
      order_no: ord.order_no,
      customer_name: ord.customer_name,
      glass_name: ord.glass_name,
      thickness_mm: ord.thickness_mm,
      qty: ord.qty,
      sqft: ord.sqft,
      stage: ord.stage,
      priority,
      polish: ord.polish,
      farma_alert: ord.farma_alert,
      remarks: ord.remarks,
      pieces: (ord.pieces || []).map((p) => ({
        sr: p.sr,
        width_mm: p.width_mm,
        height_mm: p.height_mm,
        qty: p.qty,
        sqft: p.sqft,
        piece_type: p.piece_type,
        special: p.special,
        polish: p.polish,
        bevel_mm: p.bevel_mm,
        holes: p.holes,
        cutouts: p.cutouts,
        frosting: p.frosting,
        toughening: p.toughening,
        remarks: p.remarks,
        needs_details: p.needs_details,
      })),
      sync_piece_stages: false,
    });
  };

  const handleQuickSetPolish = async (ord: Order, polish: string) => {
    await handleSaveEditedOrder({
      order_id: ord.id,
      order_no: ord.order_no,
      customer_name: ord.customer_name,
      glass_name: ord.glass_name,
      thickness_mm: ord.thickness_mm,
      qty: ord.qty,
      sqft: ord.sqft,
      stage: ord.stage,
      priority: ord.priority,
      polish,
      farma_alert: ord.farma_alert,
      remarks: ord.remarks,
      pieces: (ord.pieces || []).map((p) => ({
        sr: p.sr,
        width_mm: p.width_mm,
        height_mm: p.height_mm,
        qty: p.qty,
        sqft: p.sqft,
        piece_type: p.piece_type,
        special: p.special,
        polish,
        bevel_mm: p.bevel_mm,
        holes: p.holes,
        cutouts: p.cutouts,
        frosting: p.frosting,
        toughening: p.toughening,
        remarks: p.remarks,
        needs_details: p.needs_details,
      })),
      sync_piece_stages: false,
    });
  };

  const handleDuplicateOrder = async (ord: Order) => {
    const newNo = `${ord.order_no}-COPY`;
    if (isTauri()) {
      await api.addOrder({
        order_no: newNo,
        pi_no: '',
        customer_name: ord.customer_name,
        glass_name: ord.glass_name,
        thickness_mm: ord.thickness_mm,
        qty: ord.qty,
        sqft: ord.sqft,
        stage: 'PENDING AT CUTTING',
        priority: ord.priority || 'NORMAL',
        polish: ord.polish || 'CEP',
        source: 'Duplicate',
        order_date: new Date().toISOString().slice(0, 10),
        farma_alert: ord.farma_alert,
        remarks: ord.remarks,
        pdf_path: ord.pdf_path,
        is_recut: false,
        parent_order_no: ord.order_no,
        pieces: (ord.pieces || []).map((p) => ({
          sr: p.sr,
          height_mm: p.height_mm,
          width_mm: p.width_mm,
          qty: p.qty,
          sqft: p.sqft,
          piece_type: p.piece_type,
          special: p.special,
          polish: p.polish,
          bevel_mm: p.bevel_mm,
          holes: p.holes,
          cutouts: p.cutouts,
          frosting: p.frosting,
          toughening: p.toughening,
          remarks: p.remarks,
          needs_details: p.needs_details,
        })),
      });
      await reloadAll();
    } else {
      setOrders((prev) => [{ ...ord, id: Date.now(), order_no: newNo, stage: 'PENDING AT CUTTING' }, ...prev]);
    }
    notify(`Duplicated → #${newNo}`);
  };

  const handleAutoFillSizes = async (onlyOrderId?: number) => {
    if (!isTauri()) {
      notify('Auto-Fill Sizes runs inside GlassPulse.exe (scans Documents, Downloads, Vault & Auto-Capture)');
      return;
    }
    setAutoFillBusy(true);
    notify(
      lang === 'hi'
        ? 'Documents, Downloads, Vault और Auto-Capture से PDF स्कैन हो रहे हैं…'
        : 'Scanning Documents, Downloads, Vault & Auto-Capture for PDF sizes…'
    );
    try {
      const res = await api.autoFillSizesFromPdfs(onlyOrderId ?? null);
      await reloadAll();
      notify(
        lang === 'hi'
          ? `${res.folders_scanned} फ़ोल्डर, ${res.pdfs_scanned} PDF जाँचे — ${res.orders_filled} ऑर्डर में ${res.total_pieces_added} साइज़ भरे गए!`
          : `Scanned ${res.folders_scanned} folders / ${res.pdfs_scanned} PDFs — filled ${res.orders_filled} order(s) with ${res.total_pieces_added} piece size(s)!`
      );
    } catch (e) {
      notify(String(e));
    } finally {
      setAutoFillBusy(false);
    }
  };

  // Actions
  const handleQuickSearchEnter = async (e: React.KeyboardEvent) => {
    if (e.key !== 'Enter') return;
    if (isTauri()) {
      const parsed = await api.quickCommandParse(searchText);
      if (parsed) {
        notify(`${parsed.glass_label}: ${parsed.width_mm}×${parsed.height_mm}mm × ${parsed.qty} = ${parsed.sqft_total} sq.ft`);
        return;
      }
    }
    setRoute('orders');
  };

  const handleLogBreakage = async (ord: Order) => {
    if (isTauri()) {
      await api.logBreakage(ord.id, null, 600, 900, 1, 'Shop-floor breakage', true);
      await reloadAll();
    } else {
      const remake: Order = {
        ...ord,
        id: Date.now(),
        order_no: `${ord.order_no}-RM`,
        priority: 'REMAKE',
        is_recut: true,
        stage: 'PENDING AT CUTTING',
        qty: 1,
        amount: 0,
      };
      setOrders((prev) => [remake, ...prev]);
    }
    notify(`${ord.order_no} → ${t('stageRemake')} queue added!`);
  };

  const handleWhatsappCopy = async (ord: Order) => {
    const text = isTauri()
      ? await api.whatsappOrderText(ord)
      : `*${LOCKED_SHOP_NAME}*\nOrder: #${ord.order_no}\nParty: ${ord.customer_name}\nGlass: ${ord.glass_name}\nQty: ${ord.qty} pcs | ${ord.sqft.toFixed(2)} sq.ft\nStatus: ${ord.stage}`;
    try {
      await navigator.clipboard.writeText(text);
      notify('WhatsApp summary copied!');
    } catch {
      notify('Copied ready text');
    }
  };

  const handleAddNewOrder = async () => {
    if (!noOrderNo.trim() || !noParty.trim()) return notify('Enter Order No and Party Name');
    if (isTauri()) {
      await api.addOrder({
        order_no: noOrderNo,
        pi_no: '',
        customer_name: noParty,
        glass_name: noGlass,
        thickness_mm: parseFloat(noGlass) || 6,
        qty: noQty,
        sqft: noSqft,
        stage: 'PENDING AT CUTTING',
        priority: 'NORMAL',
        polish: 'CEP',
        source: 'Quick Entry',
        order_date: new Date().toISOString().slice(0, 10),
        farma_alert: '',
        remarks: '',
        pdf_path: '',
        is_recut: false,
        parent_order_no: '',
        pieces: [],
      });
      await reloadAll();
    } else {
      setOrders((prev) => [
        {
          id: Date.now(),
          order_no: noOrderNo.toUpperCase(),
          pi_no: '',
          customer_name: noParty,
          glass_name: noGlass,
          thickness_mm: parseFloat(noGlass) || 6,
          qty: noQty,
          sqft: noSqft,
          stage: 'PENDING AT CUTTING',
          priority: 'NORMAL',
          polish: 'CEP',
          delivery_mode: '',
          source: 'Quick Entry',
          order_date: new Date().toISOString().slice(0, 10),
          cut_date: '',
          expected_delivery_date: '',
          completed_at: '',
          amount: 0,
          farma_alert: '',
          remarks: '',
          pdf_path: '',
          is_recut: false,
          parent_order_no: '',
          created_at: '',
          updated_at: '',
          pieces: [],
        },
        ...prev,
      ]);
    }
    setShowNewOrder(false);
    setNoOrderNo('');
    setNoParty('');
    notify('Order saved to Pending Cutting!');
  };

  const handleRunOptimizer = async () => {
    if (!isTauri()) {
      notify('Optimized demo layout refreshed (84.6% yield, 1 remnant reused)');
      return;
    }
    try {
      const mm = parseFloat(optGlass) || 6;
      const stockSheets = inventory
        .filter((i) => i.qty > 0)
        .map((i) => {
          const [w, h] = i.sheet_size.toLowerCase().split('x').map((n) => parseFloat(n) || 2440);
          return {
            source_kind: 'SHEET',
            source_id: i.id,
            code: `${i.brand}-${i.id}`,
            glass_name: i.item_name,
            thickness_mm: i.thickness_mm,
            batch_code: '',
            width_mm: w || 2440,
            height_mm: h || 1830,
            qty_available: i.qty,
            rack_code: i.rack_code || 'Rack A-1',
            defect_zones: [],
          };
        });
      const reqs = [
        { id: 'P1', order_no: 'ORD-1', customer_name: 'Shop', sr: '1', glass_name: optGlass, width_mm: 900, height_mm: 700, qty: 2, polish: 'CEP', allow_rotate: true, has_edgework: true, has_bevel: false, holes: 0, cutouts: 0, batch_code: '' },
        { id: 'P2', order_no: 'ORD-1', customer_name: 'Shop', sr: '2', glass_name: optGlass, width_mm: 1180, height_mm: 860, qty: 2, polish: 'CEP', allow_rotate: true, has_edgework: true, has_bevel: false, holes: 0, cutouts: 0, batch_code: '' },
      ];
      const plan = await api.runOptimizer({
        glassName: optGlass,
        thicknessMm: mm,
        requests: reqs,
        stockSheets,
        settings: {
          kerf_mm: optKerf,
          trim_mm: optTrim,
          polish_margin_mm: 0,
          margin_both_sides: true,
          min_offcut_mm: 150,
          stage_mode: optStageMode,
          effort_mode: optEffort,
          remnant_first: optRemnantFirst,
          directional_keywords: 'MORU,FLUTE,FLUTED,RIBBED,REEDED,LINE,LINED,KASUMI,STRIPED',
        },
      });
      setCutPlan(plan);
      setActiveSheetIdx(0);
      notify(`Cut plan ready: ${plan.yield_pct}% yield · ${plan.remnants_reused} remnants reused`);
    } catch (e) {
      notify(String(e));
    }
  };

  const handleShowQr = async (payload: string, label: string) => {
    setQrLabel(label);
    if (isTauri()) {
      const svg = await api.generateQrSvg(payload, 180);
      setQrSvg(svg);
    } else {
      setQrSvg(`<svg viewBox="0 0 120 120" width="180" height="180" xmlns="http://www.w3.org/2000/svg"><rect width="120" height="120" fill="#fff"/><rect x="10" y="10" width="34" height="34" fill="none" stroke="#1C1917" stroke-width="6"/><rect x="20" y="20" width="14" height="14" fill="#1C1917"/><rect x="76" y="10" width="34" height="34" fill="none" stroke="#1C1917" stroke-width="6"/><rect x="86" y="20" width="14" height="14" fill="#1C1917"/><rect x="10" y="76" width="34" height="34" fill="none" stroke="#1C1917" stroke-width="6"/><rect x="20" y="86" width="14" height="14" fill="#1C1917"/><rect x="52" y="52" width="16" height="16" fill="#1F7A54"/><rect x="76" y="76" width="12" height="12" fill="#1C1917"/><rect x="94" y="94" width="16" height="16" fill="#1C1917"/></svg>`);
    }
  };

  const handleCheckUpdate = async () => {
    if (!isTauri()) {
      notify('Running in browser preview — auto-updater runs inside GlassPulse.exe');
      return;
    }
    try {
      const info = await api.checkUpdate();
      setUpdateInfo(info);
      notify(info.is_newer ? `Update available: v${info.version}` : 'GlassPulse is up to date!');
    } catch (e) {
      notify(String(e));
    }
  };

  const handleSaveSettings = async () => {
    if (isTauri() && cfg) {
      await api.saveConfig({
        ...cfg,
        theme,
        language: lang,
        github_repo: LOCKED_GITHUB_REPO,
        shop_name: LOCKED_SHOP_NAME,
        opt_kerf_mm: optKerf,
        opt_trim_mm: optTrim,
      });
    }
    notify('Settings saved!');
  };

  const toggleSort = (col: typeof sortCol) => {
    if (sortCol === col) setSortAsc((a) => !a);
    else {
      setSortCol(col);
      setSortAsc(true);
    }
  };

  const navItems: { id: Route; label: string; icon: React.ReactNode }[] = [
    { id: 'dashboard', label: t('navDashboard'), icon: <LayoutDashboard size={18} /> },
    { id: 'pdf_vault', label: t('navPdfVault'), icon: <FileText size={18} /> },
    { id: 'orders', label: t('navOrders'), icon: <Layers size={18} /> },
    { id: 'wo', label: t('navWo'), icon: <Truck size={18} /> },
    { id: 'optimizer', label: t('navOptimizer'), icon: <Scissors size={18} /> },
    { id: 'inventory', label: t('navInventory'), icon: <Boxes size={18} /> },
    { id: 'analytics', label: t('navAnalytics'), icon: <BarChart3 size={18} /> },
    { id: 'recovery', label: t('navRecovery'), icon: <DatabaseBackup size={18} /> },
    { id: 'settings', label: t('navSettings'), icon: <Settings size={18} /> },
  ];

  const activeSheet = cutPlan.sheets[activeSheetIdx] ?? cutPlan.sheets[0];

  return (
    <div className={`app-shell ${collapsed ? 'collapsed' : ''}`}>
      {/* Scoped Liquid Glass Navigation Rail */}
      <aside className="liquid-nav" aria-label="Main navigation">
        <div className="brand-row">
          <img src="/glasspulse-icon.png" alt="GlassPulse" />
          {!collapsed && (
            <div style={{ minWidth: 0 }}>
              <div className="brand-name">GlassPulse</div>
              <div className="brand-sub">{t('appSub')}</div>
            </div>
          )}
        </div>

        {navItems.map((it) => (
          <button
            key={it.id}
            type="button"
            className={`nav-item ${route === it.id ? 'active' : ''}`}
            onClick={() => setRoute(it.id)}
            title={it.label}
          >
            {it.icon}
            {!collapsed && <span>{it.label}</span>}
          </button>
        ))}

        <div className="spacer" />
        <button
          type="button"
          className="nav-item"
          onClick={() => setCollapsed((c) => !c)}
          aria-label="Toggle sidebar"
        >
          {collapsed ? <PanelLeftOpen size={18} /> : <PanelLeftClose size={18} />}
          {!collapsed && <span>{lang === 'hi' ? 'मेनू छोटा करें' : 'Collapse'}</span>}
        </button>
      </aside>

      {/* Main Column */}
      <div className="main-col">
        {/* Top Bar with Central Command/Search/Barcode Input Box */}
        <header className="top-bar">
          <div className="central-search">
            <Search size={16} className="search-icon" />
            <input
              ref={searchRef}
              value={searchText}
              onChange={(e) => setSearchText(e.target.value)}
              onKeyDown={handleQuickSearchEnter}
              placeholder={t('searchPlaceholder')}
              aria-label="Global search and command input"
            />
            <span className="kbd-hint">Ctrl+K</span>
          </div>

          <button
            type="button"
            className="btn btn-sm"
            onClick={() => setLang((l) => (l === 'hi' ? 'en-IN' : 'hi'))}
            title="Switch language"
          >
            <Languages size={15} />
            <span>{t('langToggle')}</span>
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => setTheme((th) => (th === 'light' ? 'dark' : 'light'))}
            aria-label={t('themeToggle')}
            title={t('themeToggle')}
          >
            {theme === 'light' ? <Moon size={15} /> : <Sun size={15} />}
          </button>
          <span className={`badge ${liveConnected ? 'badge-green' : ''}`}>
            {liveConnected ? 'Local SQLite Live' : 'UI Preview'}
          </span>
        </header>

        {/* Scrollable Workspace Content */}
        <main className="content-scroll gp-enter" key={route}>
          {route === 'dashboard' && (
            <>
              <div className="page-header">
                <div>
                  <h1 className="page-title">{t('navDashboard')}</h1>
                  <p className="page-subtitle">
                    {lang === 'hi'
                      ? 'आज का प्रोडक्शन, स्टॉक और यील्ड सारांश — 100% लोकल व सुरक्षित'
                      : 'Today’s production, inventory, and cutting yield — 100% local & private'}
                  </p>
                </div>
                <div className="row-flex">
                  <button type="button" className="btn" onClick={() => setRoute('optimizer')}>
                    <Scissors size={15} />
                    {t('optimizeBtn')}
                  </button>
                </div>
              </div>

              <div className="kpi-grid">
                <button type="button" className="kpi-card" onClick={() => setRoute('orders')}>
                  <div className="kpi-label">{t('kpiTodayCut')}</div>
                  <div className="kpi-value">{todayCutSqft.toFixed(1)} sf</div>
                  <div className="kpi-meta">{orders.filter((o) => o.cut_date).length} orders cut</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => setRoute('optimizer')}>
                  <div className="kpi-label">{t('kpiAvgYield')}</div>
                  <div className="kpi-value">{cutPlan.yield_pct.toFixed(1)}%</div>
                  <div className="kpi-meta">{cutPlan.remnants_reused} remnants reused</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => setRoute('orders')}>
                  <div className="kpi-label">{t('kpiPending')}</div>
                  <div className="kpi-value">{pendingOrders.length}</div>
                  <div className="kpi-meta">
                    {pendingOrders.reduce((s, o) => s + o.sqft, 0).toFixed(1)} sq.ft queued
                  </div>
                </button>
                <button type="button" className="kpi-card" onClick={() => { setInvTab('alerts'); setRoute('inventory'); }}>
                  <div className="kpi-label">{t('kpiLowStock')}</div>
                  <div className="kpi-value">{lowStockList.length}</div>
                  <div className="kpi-meta">
                    {inventory.filter((i) => i.qty <= 0).length} out of stock
                  </div>
                </button>
                <button type="button" className="kpi-card" onClick={() => setRoute('orders')}>
                  <div className="kpi-label">{t('kpiBreakage')}</div>
                  <div className="kpi-value">{breakageRate}%</div>
                  <div className="kpi-meta">{breakageCount} remake pieces</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => { setInvTab('remnants'); setRoute('inventory'); }}>
                  <div className="kpi-label">{t('kpiRemnants')}</div>
                  <div className="kpi-value">{remnants.length}</div>
                  <div className="kpi-meta">
                    {remnants.reduce((s, r) => s + r.sqft, 0).toFixed(1)} sq.ft ready
                  </div>
                </button>
              </div>

              <div className="kpi-grid">
                <button type="button" className="kpi-card" onClick={() => { setStageGroupFilter('PENDING'); setSubStageFilter('ALL'); setRoute('orders'); }}>
                  <div className="kpi-label">{t('stagePending')}</div>
                  <div className="kpi-value">{groupCounts.PENDING}</div>
                  <div className="kpi-meta">PENDING AT CUTTING</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => { setStageGroupFilter('PROCESSING'); setSubStageFilter('ALL'); setRoute('orders'); }}>
                  <div className="kpi-label">{t('stageProcessing')}</div>
                  <div className="kpi-value">{groupCounts.PROCESSING}</div>
                  <div className="kpi-meta">Govind · Shankar · Gaffar · Sourabh · Lavkush · Cut Done</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => { setStageGroupFilter('READY'); setSubStageFilter('ALL'); setRoute('orders'); }}>
                  <div className="kpi-label">{t('stageReady')}</div>
                  <div className="kpi-value">{groupCounts.READY}</div>
                  <div className="kpi-meta">Dispatch · Pickup · Plant</div>
                </button>
                <button type="button" className="kpi-card" onClick={() => { setStageGroupFilter('CLOSED'); setSubStageFilter('ALL'); setRoute('orders'); }}>
                  <div className="kpi-label">{t('stageClosed')}</div>
                  <div className="kpi-value">{groupCounts.CLOSED}</div>
                  <div className="kpi-meta">Delivered · Dispatched · Sent Plant · Rejected</div>
                </button>
              </div>

              <div className="grid-2 mb-16">
                <section className="card">
                  <div className="row-flex mb-12">
                    <strong>{lang === 'hi' ? 'साप्ताहिक कटिंग ट्रेंड (Sq.Ft)' : 'Weekly Cutting Trend (Sq.Ft)'}</strong>
                    <span className="spacer" />
                    <span className="badge badge-green">Live</span>
                  </div>
                  <TrendLineSvg
                    labels={['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Today']}
                    values={[142, 188, 165, 224, 198, 256, Math.max(Math.round(todayCutSqft), 41)]}
                  />
                </section>

                <section className="card">
                  <div className="row-flex mb-12">
                    <strong>{lang === 'hi' ? 'ग्लास के अनुसार ऑर्डर वॉल्यूम' : 'Volume by Glass Variety'}</strong>
                  </div>
                  <GreenBarChart
                    data={orders.slice(0, 5).map((o) => ({ label: o.glass_name, value: o.sqft }))}
                    unit="sf"
                  />
                </section>
              </div>
            </>
          )}

          {route === 'orders' && (() => {
            const groupSubStages =
              stageGroupFilter === 'PROCESSING'
                ? PROCESSING_STAGES
                : stageGroupFilter === 'READY'
                  ? READY_STAGES
                  : stageGroupFilter === 'CLOSED'
                    ? CLOSED_STAGES
                    : stageGroupFilter === 'PENDING'
                      ? PENDING_STAGES
                      : [];
            const kanbanCols =
              stageGroupFilter === 'ALL'
                ? ALL_STAGES
                : ALL_STAGES.filter((s) => s.group === stageGroupFilter);
            const allVisibleSelected =
              filteredOrders.length > 0 &&
              filteredOrders.every((o) => selectedOrderIds.includes(o.id));
            return (
            <>
              <div className="page-header">
                <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, flexWrap: 'wrap' }}>
                  <h1 className="page-title">{t('navOrders')}</h1>
                  <span className="small muted">
                    {filteredOrders.length} {lang === 'hi' ? 'ऑर्डर' : 'orders'} ·{' '}
                    {lang === 'hi' ? 'सभी 14 स्टेज · राइट-क्लिक / ⋮ सभी ऑप्शन' : 'All 14 stages · Right-click / ⋮ for actions'}
                  </span>
                </div>
                <div className="row-flex" style={{ gap: 6 }}>
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={autoFillBusy}
                    onClick={() => handleAutoFillSizes()}
                    title={lang === 'hi' ? 'Documents, Downloads, Vault व Auto-Capture से PDF साइज़ खोजकर भरें' : 'Scan Documents, Downloads, Vault & Auto-Capture to fill missing sizes'}
                  >
                    <FolderSearch size={14} />
                    {autoFillBusy
                      ? lang === 'hi' ? 'स्कैन हो रहा है…' : 'Scanning…'
                      : lang === 'hi' ? 'Auto-Fill Sizes' : 'Auto-Fill Sizes'}
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm btn-primary"
                    onClick={() => setShowNewOrder(true)}
                  >
                    <Plus size={14} />
                    {lang === 'hi' ? 'नया ऑर्डर' : 'New Order'}
                  </button>
                  <button type="button" className={`btn btn-sm ${orderView === 'table' ? 'btn-primary' : ''}`} onClick={() => setOrderView('table')}>
                    {t('tableView')}
                  </button>
                  <button type="button" className={`btn btn-sm ${orderView === 'kanban' ? 'btn-primary' : ''}`} onClick={() => setOrderView('kanban')}>
                    {t('kanbanView')}
                  </button>
                </div>
              </div>

              {/* Main Stage Group Tabs */}
              <div className="tabs" role="tablist" aria-label="Production stage groups">
                {(
                  [
                    ['ALL', `${t('stageAll')} (${groupCounts.ALL})`],
                    ['PENDING', `${t('stagePending')} (${groupCounts.PENDING})`],
                    ['PROCESSING', `${t('stageProcessing')} (${groupCounts.PROCESSING})`],
                    ['READY', `${t('stageReady')} (${groupCounts.READY})`],
                    ['CLOSED', `${t('stageClosed')} (${groupCounts.CLOSED})`],
                  ] as [StageGroup, string][]
                ).map(([grp, lbl]) => (
                  <button
                    key={grp}
                    type="button"
                    role="tab"
                    aria-selected={stageGroupFilter === grp}
                    className={`tab-btn ${stageGroupFilter === grp ? 'active' : ''}`}
                    onClick={() => {
                      setStageGroupFilter(grp);
                      setSubStageFilter('ALL');
                    }}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              {/* Worker / Post-Cut Sub-Stage Filter Pills */}
              {groupSubStages.length > 1 && (
                <div className="row-flex mb-12" role="group" aria-label="Sub-stage filters">
                  <button
                    type="button"
                    className={`btn btn-sm ${subStageFilter === 'ALL' ? 'btn-primary' : ''}`}
                    onClick={() => setSubStageFilter('ALL')}
                  >
                    ALL ({groupCounts[stageGroupFilter]})
                  </button>
                  {groupSubStages.map((stKey) => {
                    const meta = ALL_STAGES.find((s) => s.key === stKey);
                    return (
                      <button
                        key={stKey}
                        type="button"
                        className={`btn btn-sm ${subStageFilter === stKey ? 'btn-primary' : ''}`}
                        onClick={() => setSubStageFilter(stKey)}
                      >
                        {lang === 'hi' ? meta?.labelHi ?? stKey : meta?.labelEn ?? stKey} ({stageCounts[stKey] ?? 0})
                      </button>
                    );
                  })}
                </div>
              )}

              {/* Sticky Bulk Action Bar (Move + Delete Selected ALWAYS visible when 1+ orders checked) */}
              {selectedOrderIds.length > 0 && (
                <div
                  className="card mb-12"
                  style={{
                    padding: '10px 14px',
                    position: 'sticky',
                    top: 0,
                    zIndex: 30,
                    border: '1.5px solid var(--accent)',
                    boxShadow: '0 6px 20px rgba(0,0,0,0.12)',
                  }}
                >
                  <div className="row-flex">
                    <span className="badge badge-green">
                      {selectedOrderIds.length} {t('selectedCount')}
                    </span>
                    <select
                      className="select"
                      style={{ height: 32 }}
                      value={bulkStage}
                      onChange={(e) => setBulkStage(e.target.value)}
                      aria-label="Bulk target stage"
                    >
                      {ALL_STAGES.map((st) => (
                        <option key={st.key} value={st.key}>
                          {lang === 'hi' ? `${st.labelHi} (${st.key})` : st.labelEn}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={() => handleMoveStage(selectedOrderIds, bulkStage)}
                    >
                      {t('bulkMoveBtn')}
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      style={{ fontWeight: 700, borderColor: 'var(--danger-ink)' }}
                      onClick={() => handleDeleteOrders(selectedOrderIds)}
                    >
                      <Trash2 size={14} />{' '}
                      {lang === 'hi'
                        ? `डिलीट करें (${selectedOrderIds.length})`
                        : `Delete Selected (${selectedOrderIds.length})`}
                    </button>
                    <span className="spacer" />
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => setSelectedOrderIds([])}
                    >
                      Clear
                    </button>
                  </div>
                </div>
              )}

              {/* Summary Totals Strip for visible orders */}
              {(() => {
                const uniqueGlasses = new Set(
                  filteredOrders.map((o) => o.glass_name.trim().toUpperCase()).filter(Boolean)
                ).size;
                const totalSizes = filteredOrders.reduce((s, o) => s + (o.pieces?.length || 0), 0);
                const totalPcs = filteredOrders.reduce((s, o) => s + (o.qty || 0), 0);
                const totalSqft = filteredOrders.reduce((s, o) => s + (o.sqft || 0), 0);
                const totalHoles = filteredOrders.reduce(
                  (s, o) => s + (o.pieces || []).reduce((h, p) => h + (p.holes || 0), 0),
                  0
                );
                const totalCo = filteredOrders.reduce(
                  (s, o) => s + (o.pieces || []).reduce((c, p) => c + (p.cutouts || 0), 0),
                  0
                );
                const toggleExpand = (id: number) => {
                  setExpandedOrderIds((prev) =>
                    prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
                  );
                };
                const mmToIn = (mm: number) => (mm > 0 ? (mm / 25.4).toFixed(1) : '-');
                return (
                  <>
                    <div className="summary-strip">
                      <div className="summary-cell">
                        <div className="label">{lang === 'hi' ? 'ऑर्डर' : 'Orders'}</div>
                        <div className="val">{filteredOrders.length}</div>
                      </div>
                      <div className="summary-cell">
                        <div className="label">{lang === 'hi' ? 'ग्लास टाइप' : 'Glass Types'}</div>
                        <div className="val">{uniqueGlasses}</div>
                      </div>
                      <div className="summary-cell">
                        <div className="label">{lang === 'hi' ? 'कुल साइज़ रो' : 'Total Sizes'}</div>
                        <div className="val">{totalSizes}</div>
                      </div>
                      <div className="summary-cell">
                        <div className="label">{lang === 'hi' ? 'कुल पीस (Qty)' : 'Total Pieces'}</div>
                        <div className="val accent">{totalPcs} pcs</div>
                      </div>
                      <div className="summary-cell">
                        <div className="label">{lang === 'hi' ? 'कुल क्षेत्रफल' : 'Total Sq.Ft'}</div>
                        <div className="val">{totalSqft.toFixed(2)} sf</div>
                      </div>
                      <div className="summary-cell">
                        <div className="label">Holes / CO</div>
                        <div className="val">{totalHoles}H / {totalCo}CO</div>
                      </div>
                    </div>

                    {orderView === 'kanban' ? (
                      <div
                        className="kanban-grid"
                        style={{ gridTemplateColumns: `repeat(${kanbanCols.length}, minmax(255px, 1fr))` }}
                      >
                        {kanbanCols.map((col) => {
                          const colOrders = filteredOrders.filter(
                            (o) => o.stage.trim().toUpperCase() === col.key
                          );
                          const colPcs = colOrders.reduce((s, o) => s + (o.qty || 0), 0);
                          return (
                            <div key={col.key} className="kanban-col">
                              <div className="row-flex" style={{ marginBottom: 4 }}>
                                <strong className="small">{lang === 'hi' ? col.labelHi : col.labelEn}</strong>
                                <span className="spacer" />
                                <span className="badge badge-green">{colOrders.length}</span>
                              </div>
                              <div className="small muted mb-12" style={{ fontSize: 10.5 }}>
                                {col.key} · <span className="tabular">{colPcs} pcs</span>
                              </div>
                              {colOrders.map((o) => {
                                const oHoles = (o.pieces || []).reduce((h, p) => h + (p.holes || 0), 0);
                                const oCo = (o.pieces || []).reduce((c, p) => c + (p.cutouts || 0), 0);
                                const isOpen = expandedOrderIds.includes(o.id);
                                return (
                                  <div
                                    key={o.id}
                                    className="kanban-card"
                                    onContextMenu={(e) => {
                                      e.preventDefault();
                                      setCtxMenu({ x: e.clientX, y: e.clientY, order: o });
                                    }}
                                    title={lang === 'hi' ? 'राइट-क्लिक करें सभी ऑप्शन के लिए' : 'Right-click for more options'}
                                  >
                                    <div className="row-flex" style={{ gap: 6 }}>
                                      <input
                                        type="checkbox"
                                        checked={selectedOrderIds.includes(o.id)}
                                        onChange={(e) => {
                                          setSelectedOrderIds((prev) =>
                                            e.target.checked ? [...prev, o.id] : prev.filter((id) => id !== o.id)
                                          );
                                        }}
                                        aria-label={`Select order ${o.order_no}`}
                                        style={{ width: 15, height: 15 }}
                                      />
                                      <strong className="small tabular">#{o.order_no}</strong>
                                      {o.order_date && <span className="small muted">{formatOrderDate(o.order_date)}</span>}
                                      <span className="spacer" />
                                      {o.priority !== 'NORMAL' && (
                                        <span className={`badge ${o.priority === 'REMAKE' ? 'badge-danger' : 'badge-warn'}`}>
                                          {o.priority}
                                        </span>
                                      )}
                                    </div>
                                    <div className="kanban-divider" />
                                    <div style={{ fontWeight: 600, fontSize: 13 }}>{o.customer_name}</div>
                                    <div className="small" style={{ color: 'var(--accent)', fontWeight: 600, marginTop: 2 }}>
                                      {o.glass_name}
                                    </div>
                                    <div className="row-flex" style={{ gap: 5, marginTop: 6, flexWrap: 'wrap' }}>
                                      <span className="badge">{o.thickness_mm}mm</span>
                                      {o.polish && <span className="badge">{o.polish}</span>}
                                      <span className="badge badge-green tabular">{o.qty} pcs</span>
                                      <span className="badge tabular">{o.sqft.toFixed(2)} sf</span>
                                      <span className="badge tabular">
                                        {o.pieces?.length || 0} {lang === 'hi' ? 'साइज़' : 'sizes'}
                                      </span>
                                      {(oHoles > 0 || oCo > 0) && (
                                        <span className="badge tabular">{oHoles}H/{oCo}CO</span>
                                      )}
                                    </div>
                                    {o.farma_alert && (
                                      <div className="mt-12">
                                        <span className="badge badge-danger">{o.farma_alert}</span>
                                      </div>
                                    )}
                                    {o.remarks && (
                                      <div className="small muted" style={{ marginTop: 6 }}>
                                        {o.remarks}
                                      </div>
                                    )}
                                    {o.pieces && o.pieces.length > 0 && (
                                      <div style={{ marginTop: 6 }}>
                                        <button
                                          type="button"
                                          className="btn btn-sm"
                                          style={{ height: 24, fontSize: 11, padding: '0 8px' }}
                                          onClick={() => toggleExpand(o.id)}
                                        >
                                          {isOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                                          {lang === 'hi' ? 'साइज़ देखें' : 'View Sizes'} ({o.pieces.length})
                                        </button>
                                        {isOpen && (
                                          <div style={{ marginTop: 6, fontSize: 11.2, border: '1px solid var(--border)', borderRadius: 8, overflow: 'hidden' }}>
                                            {o.pieces.map((p, pi) => (
                                              <div
                                                key={`${p.sr}-${pi}`}
                                                className="tabular"
                                                style={{
                                                  padding: '4px 7px',
                                                  borderBottom: pi < o.pieces.length - 1 ? '1px solid var(--border)' : 'none',
                                                  background: pi % 2 === 1 ? 'var(--surface-subtle)' : 'var(--surface)',
                                                }}
                                              >
                                                <strong>#{p.sr}</strong>: {Math.round(p.width_mm)}×{Math.round(p.height_mm)}mm ×<strong>{p.qty}</strong>
                                                {(p.holes > 0 || p.cutouts > 0) ? ` · ${p.holes}H/${p.cutouts}CO` : ''}
                                              </div>
                                            ))}
                                          </div>
                                        )}
                                      </div>
                                    )}
                                    <div className="kanban-divider" />
                                    <select
                                      className="select"
                                      style={{ width: '100%', height: 30, fontSize: 11.5 }}
                                      value={o.stage}
                                      onChange={(e) => handleMoveStage([o.id], e.target.value)}
                                      aria-label={`Move order ${o.order_no} stage`}
                                    >
                                      {ALL_STAGES.map((st) => (
                                        <option key={st.key} value={st.key}>
                                          {lang === 'hi' ? st.labelHi : st.labelEn}
                                        </option>
                                      ))}
                                    </select>
                                    <div className="row-flex" style={{ marginTop: 8, flexWrap: 'wrap', gap: 6 }}>
                                      <button
                                        type="button"
                                        className="btn btn-sm"
                                        onClick={() => setEditingOrder(o)}
                                        title={lang === 'hi' ? 'एडिट / मॉडिफाई' : 'Edit / Modify'}
                                      >
                                        <Pencil size={12} /> {lang === 'hi' ? 'एडिट' : 'Edit'}
                                      </button>
                                      <button
                                        type="button"
                                        className="btn btn-sm btn-danger"
                                        onClick={() => handleDeleteOrders([o.id], o.order_no)}
                                        title={lang === 'hi' ? 'डिलीट करें' : 'Delete Order'}
                                      >
                                        <Trash2 size={12} /> {lang === 'hi' ? 'डिलीट' : 'Delete'}
                                      </button>
                                      <button type="button" className="btn btn-sm" onClick={() => handleLogBreakage(o)} title={t('logBreakage')}>
                                        <AlertTriangle size={12} />
                                      </button>
                                    </div>
                                  </div>
                                );
                              })}
                            </div>
                          );
                        })}
                      </div>
                    ) : (
                      <div className="table-wrap" role="region" aria-label="Orders table" tabIndex={0}>
                        <table className="gp-table compact" style={{ minWidth: 920 }}>
                          <thead>
                            <tr>
                              <th scope="col" style={{ width: 30, textAlign: 'center' }}>
                                <input
                                  type="checkbox"
                                  checked={allVisibleSelected}
                                  onChange={(e) => {
                                    if (e.target.checked) {
                                      setSelectedOrderIds(filteredOrders.map((o) => o.id));
                                    } else {
                                      setSelectedOrderIds([]);
                                    }
                                  }}
                                  aria-label="Select all visible orders"
                                  style={{ width: 13, height: 13, margin: 0, verticalAlign: 'middle' }}
                                />
                              </th>
                              <th scope="col" style={{ width: 98 }} aria-sort={sortCol === 'order_no' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                                <button type="button" onClick={() => toggleSort('order_no')}>
                                  Order # <ArrowUpDown size={11} aria-hidden="true" />
                                </button>
                              </th>
                              <th scope="col" style={{ width: 84 }}>
                                {lang === 'hi' ? 'दिनांक' : 'Date'}
                              </th>
                              <th scope="col" style={{ maxWidth: 190 }} aria-sort={sortCol === 'customer_name' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                                <button type="button" onClick={() => toggleSort('customer_name')}>
                                  {lang === 'hi' ? 'पार्टी' : 'Party'} <ArrowUpDown size={11} aria-hidden="true" />
                                </button>
                              </th>
                              <th scope="col" style={{ maxWidth: 200 }}>
                                {lang === 'hi' ? 'ग्लास नाम' : 'Glass Name'}
                              </th>
                              <th scope="col" style={{ width: 88 }}>
                                Thk / Pol
                              </th>
                              <th scope="col" className="num" style={{ width: 58 }}>
                                {lang === 'hi' ? 'साइज़' : 'Sizes'}
                              </th>
                              <th scope="col" className="num" style={{ width: 48 }} aria-sort={sortCol === 'qty' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                                <button type="button" onClick={() => toggleSort('qty')}>Qty</button>
                              </th>
                              <th scope="col" className="num" style={{ width: 66 }} aria-sort={sortCol === 'sqft' ? (sortAsc ? 'ascending' : 'descending') : undefined}>
                                <button type="button" onClick={() => toggleSort('sqft')}>Sq.Ft</button>
                              </th>
                              <th scope="col" className="num" style={{ width: 56 }}>H/CO</th>
                              <th scope="col" style={{ width: 158 }}>{t('moveStage')}</th>
                              <th scope="col" style={{ width: 32, textAlign: 'center' }} aria-label="Menu">⋮</th>
                            </tr>
                          </thead>
                          <tbody>
                            {filteredOrders.length === 0 ? (
                              <tr>
                                <td colSpan={12} className="small muted" style={{ textAlign: 'center', padding: 20 }}>
                                  {lang === 'hi' ? 'इस स्टेज में कोई ऑर्डर नहीं है।' : 'No orders in this stage.'}
                                </td>
                              </tr>
                            ) : (
                              filteredOrders.map((o) => {
                                const isOpen = expandedOrderIds.includes(o.id);
                                const isSel = selectedOrderIds.includes(o.id);
                                const oHoles = (o.pieces || []).reduce((h, p) => h + (p.holes || 0), 0);
                                const oCo = (o.pieces || []).reduce((c, p) => c + (p.cutouts || 0), 0);
                                const sizeCount = o.pieces?.length || 0;
                                const dispDate = formatOrderDate(o.order_date);
                                const rowTitle = [
                                  `#${o.order_no}`,
                                  o.customer_name,
                                  o.glass_name,
                                  o.source ? `Source: ${o.source}` : '',
                                  o.farma_alert ? `Alert: ${o.farma_alert}` : '',
                                  o.remarks ? `Remark: ${o.remarks}` : '',
                                  lang === 'hi' ? 'राइट-क्लिक / ⋮ सभी ऑप्शन के लिए' : 'Right-click / ⋮ for all actions',
                                ]
                                  .filter(Boolean)
                                  .join(' · ');
                                return (
                                  <React.Fragment key={o.id}>
                                    <tr
                                      className={isSel ? 'selected-row' : undefined}
                                      onContextMenu={(e) => {
                                        e.preventDefault();
                                        setCtxMenu({ x: e.clientX, y: e.clientY, order: o });
                                      }}
                                      title={rowTitle}
                                    >
                                      <td style={{ textAlign: 'center' }}>
                                        <input
                                          type="checkbox"
                                          checked={isSel}
                                          onChange={(e) => {
                                            setSelectedOrderIds((prev) =>
                                              e.target.checked ? [...prev, o.id] : prev.filter((id) => id !== o.id)
                                            );
                                          }}
                                          aria-label={`Select order ${o.order_no}`}
                                          style={{ width: 13, height: 13, margin: 0, verticalAlign: 'middle' }}
                                        />
                                      </td>
                                      <td className="tabular trunc" style={{ maxWidth: 112 }}>
                                        <strong>#{o.order_no}</strong>
                                        {o.priority !== 'NORMAL' && (
                                          <span
                                            className={`badge ${o.priority === 'REMAKE' ? 'badge-danger' : 'badge-warn'}`}
                                            style={{ fontSize: 9, padding: '0 4px', marginLeft: 4, lineHeight: 1.35 }}
                                          >
                                            {o.priority === 'REMAKE' ? 'RM' : 'URG'}
                                          </span>
                                        )}
                                      </td>
                                      <td className="tabular muted" style={{ fontSize: 11.2 }}>
                                        {dispDate}
                                      </td>
                                      <td className="trunc" style={{ maxWidth: 185, fontWeight: 600 }} title={`${o.customer_name}${o.source ? ` (${o.source})` : ''}`}>
                                        {o.customer_name}
                                      </td>
                                      <td className="trunc" style={{ maxWidth: 205, fontWeight: 600, color: 'var(--accent)' }} title={`${o.glass_name}${o.remarks ? ` · ${o.remarks}` : ''}`}>
                                        {o.farma_alert && (
                                          <span className="badge badge-danger" style={{ fontSize: 9, padding: '0 4px', marginRight: 4, lineHeight: 1.3 }}>
                                            !
                                          </span>
                                        )}
                                        {o.glass_name}
                                      </td>
                                      <td className="tabular muted" style={{ fontSize: 11 }}>
                                        {o.thickness_mm}mm{o.polish ? ` · ${o.polish}` : ''}
                                      </td>
                                      <td className="num">
                                        {sizeCount > 0 ? (
                                          <button
                                            type="button"
                                            className={`btn btn-sm ${isOpen ? 'btn-primary' : ''}`}
                                            style={{ height: 20, padding: '0 6px', fontSize: 10.8, borderRadius: 5 }}
                                            onClick={() => toggleExpand(o.id)}
                                            title={lang === 'hi' ? 'पीस साइज़ देखें' : 'Expand piece sizes'}
                                          >
                                            {isOpen ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
                                            {sizeCount}
                                          </button>
                                        ) : (
                                          <button
                                            type="button"
                                            style={{
                                              background: 'transparent',
                                              border: 0,
                                              padding: '0 4px',
                                              cursor: 'pointer',
                                              color: 'var(--text-soft)',
                                              fontSize: 11,
                                            }}
                                            onClick={() => handleAutoFillSizes(o.id)}
                                            title={lang === 'hi' ? 'क्लिक करें PDF से साइज़ खोजने के लिए' : 'Click to auto-find sizes from PDFs'}
                                          >
                                            0
                                          </button>
                                        )}
                                      </td>
                                      <td className="num"><strong>{o.qty}</strong></td>
                                      <td className="num"><strong>{o.sqft.toFixed(2)}</strong></td>
                                      <td className="num tabular" style={{ fontSize: 10.8, color: oHoles > 0 || oCo > 0 ? 'var(--text)' : 'var(--text-soft)' }}>
                                        {oHoles > 0 || oCo > 0 ? `${oHoles}/${oCo}` : '-'}
                                      </td>
                                      <td>
                                        <select
                                          className="select"
                                          style={{ height: 22, padding: '0 4px', fontSize: 10.8, width: 152, borderRadius: 5 }}
                                          value={o.stage}
                                          onChange={(e) => handleMoveStage([o.id], e.target.value)}
                                          aria-label={`Stage for order ${o.order_no}`}
                                        >
                                          <optgroup label={t('stagePending')}>
                                            {PENDING_STAGES.map((k) => <option key={k} value={k}>{k}</option>)}
                                          </optgroup>
                                          <optgroup label={t('stageProcessing')}>
                                            {PROCESSING_STAGES.map((k) => <option key={k} value={k}>{k}</option>)}
                                          </optgroup>
                                          <optgroup label={t('stageReady')}>
                                            {READY_STAGES.map((k) => <option key={k} value={k}>{k}</option>)}
                                          </optgroup>
                                          <optgroup label={t('stageClosed')}>
                                            {CLOSED_STAGES.map((k) => <option key={k} value={k}>{k}</option>)}
                                          </optgroup>
                                        </select>
                                      </td>
                                      <td style={{ textAlign: 'center', padding: '2px 3px' }}>
                                        <button
                                          type="button"
                                          className="row-menu-btn"
                                          onMouseDown={(e) => e.stopPropagation()}
                                          onClick={(e) => {
                                            e.stopPropagation();
                                            const rect = (e.currentTarget as HTMLButtonElement).getBoundingClientRect();
                                            setCtxMenu({ x: rect.right - 270, y: rect.bottom + 2, order: o });
                                          }}
                                          title={lang === 'hi' ? 'सभी ऑप्शन (Edit, Delete, Auto-Fill...)' : 'All actions (Edit, Delete, Auto-Fill...)'}
                                          aria-label={`Actions for order ${o.order_no}`}
                                        >
                                          <MoreVertical size={14} />
                                        </button>
                                      </td>
                                    </tr>
                                    {isOpen && sizeCount > 0 && (
                                      <tr>
                                        <td colSpan={12} style={{ padding: '8px 12px', background: 'var(--surface-subtle)', whiteSpace: 'normal' }}>
                                          <div className="row-flex mb-12" style={{ marginBottom: 6 }}>
                                            <strong className="small">
                                              #{o.order_no} — {o.glass_name} ({sizeCount} {lang === 'hi' ? 'साइज़' : 'sizes'}, {o.qty} pcs, {o.sqft.toFixed(2)} sq.ft)
                                            </strong>
                                            <span className="spacer" />
                                            <button
                                              type="button"
                                              className="btn btn-sm"
                                              style={{ height: 24, fontSize: 11 }}
                                              onClick={() => setEditingOrder(o)}
                                            >
                                              <Pencil size={11} /> {lang === 'hi' ? 'पीस एडिट करें' : 'Edit Pieces'}
                                            </button>
                                          </div>
                                          <div className="sub-table-wrap">
                                            <table className="gp-subtable">
                                              <thead>
                                                <tr>
                                                  <th style={{ width: 44 }}>Sr</th>
                                                  <th className="num">Width (mm)</th>
                                                  <th className="num">Height (mm)</th>
                                                  <th className="num">Inch (W × H)</th>
                                                  <th className="num">Qty</th>
                                                  <th className="num">Sq.Ft</th>
                                                  <th>{lang === 'hi' ? 'पॉलिश' : 'Polish'}</th>
                                                  <th className="num">Hole</th>
                                                  <th className="num">CO</th>
                                                  <th>{lang === 'hi' ? 'रिमार्क' : 'Remark'}</th>
                                                  <th>Stage</th>
                                                </tr>
                                              </thead>
                                              <tbody>
                                                {o.pieces.map((p, pi) => (
                                                  <tr key={`${p.id}-${pi}`}>
                                                    <td className="tabular"><strong>{p.sr}</strong></td>
                                                    <td className="num">{Math.round(p.width_mm)}</td>
                                                    <td className="num">{Math.round(p.height_mm)}</td>
                                                    <td className="num muted">{mmToIn(p.width_mm)} × {mmToIn(p.height_mm)}"</td>
                                                    <td className="num"><strong>{p.qty}</strong></td>
                                                    <td className="num">{p.sqft.toFixed(2)}</td>
                                                    <td>{p.polish || o.polish || '-'}</td>
                                                    <td className="num">{p.holes || 0}</td>
                                                    <td className="num">{p.cutouts || 0}</td>
                                                    <td className="small">{p.remarks || '-'}</td>
                                                    <td><span className="badge" style={{ fontSize: 10 }}>{p.stage}</span></td>
                                                  </tr>
                                                ))}
                                              </tbody>
                                              <tfoot>
                                                <tr>
                                                  <td colSpan={4}>Total ({sizeCount} {lang === 'hi' ? 'साइज़' : 'sizes'})</td>
                                                  <td className="num">{o.qty} pcs</td>
                                                  <td className="num">{o.sqft.toFixed(2)}</td>
                                                  <td>{o.polish || '-'}</td>
                                                  <td className="num">{oHoles}</td>
                                                  <td className="num">{oCo}</td>
                                                  <td colSpan={2}></td>
                                                </tr>
                                              </tfoot>
                                            </table>
                                          </div>
                                        </td>
                                      </tr>
                                    )}
                                  </React.Fragment>
                                );
                              })
                            )}
                          </tbody>
                          <tfoot>
                            <tr>
                              <td colSpan={6}>
                                {lang === 'hi' ? 'कुल योग' : 'GRAND TOTAL'}: {filteredOrders.length} orders · {uniqueGlasses} glass types
                              </td>
                              <td className="num">{totalSizes}</td>
                              <td className="num">{totalPcs}</td>
                              <td className="num">{totalSqft.toFixed(2)}</td>
                              <td className="num">{totalHoles}/{totalCo}</td>
                              <td colSpan={2}></td>
                            </tr>
                          </tfoot>
                        </table>
                      </div>
                    )}
                  </>
                );
              })()}
            </>
            );
          })()}

          {route === 'optimizer' && (
            <>
              <div className="page-header">
                <div>
                  <h1 className="page-title">{t('navOptimizer')}</h1>
                  <p className="page-subtitle">
                    {lang === 'hi'
                      ? 'असली ग्लास 2-स्टेज व 3-स्टेज गिलोटिन (Score & Snap) कटिंग — Remnant-First + Grain Lock'
                      : 'True 2-stage & 3-stage glass guillotine cutting — remnant-first, grain lock & defect avoidance'}
                  </p>
                </div>
                <div className="row-flex">
                  <button
                    type="button"
                    className="btn"
                    onClick={async () => {
                      if (!isTauri()) return notify('Open GlassPulse.exe to save A4 PDF');
                      const dest = await pickSaveFile(`${cutPlan.plan_code}.pdf`, [{ name: 'PDF Document', extensions: ['pdf'] }]);
                      if (!dest) return;
                      try {
                        await api.exportCutPlanPdf(cutPlan, dest);
                        notify(`A4 Cut Plan PDF saved: ${dest}`);
                      } catch (e) {
                        notify(String(e));
                      }
                    }}
                  >
                    <Download size={15} /> {t('exportPdfBtn')}
                  </button>
                  <button type="button" className="btn" onClick={() => setMonoPrint((m) => !m)}>
                    <Printer size={15} /> {monoPrint ? 'Color View' : 'B&W Print View'}
                  </button>
                  <button type="button" className="btn btn-primary" onClick={handleRunOptimizer}>
                    <Scissors size={15} /> {t('optimizeBtn')}
                  </button>
                </div>
              </div>

              <section className="card mb-16">
                <div className="form-grid">
                  <div className="field">
                    <label>Glass Type</label>
                    <input className="input" value={optGlass} onChange={(e) => setOptGlass(e.target.value)} />
                  </div>
                  <div className="field">
                    <label>Guillotine Mode</label>
                    <select className="select" value={optStageMode} onChange={(e) => setOptStageMode(e.target.value as '2_stage' | '3_stage')}>
                      <option value="2_stage">2-Stage Guillotine</option>
                      <option value="3_stage">3-Stage Guillotine</option>
                    </select>
                  </div>
                  <div className="field">
                    <label>Solver Mode</label>
                    <select className="select" value={optEffort} onChange={(e) => setOptEffort(e.target.value as 'fast' | 'balanced' | 'max_yield')}>
                      <option value="fast">Fast</option>
                      <option value="balanced">Balanced</option>
                      <option value="max_yield">Max-Yield</option>
                    </select>
                  </div>
                  <div className="field">
                    <label>Kerf (mm)</label>
                    <input className="input tabular" type="number" step="0.5" min="0" value={optKerf} onChange={(e) => setOptKerf(Number(e.target.value))} />
                  </div>
                  <div className="field">
                    <label>Edge Trim (mm)</label>
                    <input className="input tabular" type="number" min="0" value={optTrim} onChange={(e) => setOptTrim(Number(e.target.value))} />
                  </div>
                  <div className="field" style={{ justifyContent: 'flex-end' }}>
                    <label className="row-flex" style={{ cursor: 'pointer', height: 36 }}>
                      <input type="checkbox" checked={optRemnantFirst} onChange={(e) => setOptRemnantFirst(e.target.checked)} />
                      <span>Remnant-First</span>
                    </label>
                  </div>
                </div>
              </section>

              <div className="kpi-grid">
                <div className="kpi-card"><div className="kpi-label">Yield %</div><div className="kpi-value">{cutPlan.yield_pct.toFixed(1)}%</div></div>
                <div className="kpi-card"><div className="kpi-label">Waste %</div><div className="kpi-value">{cutPlan.waste_pct.toFixed(1)}%</div></div>
                <div className="kpi-card"><div className="kpi-label">Sheets Used</div><div className="kpi-value">{cutPlan.sheets_used}</div></div>
                <div className="kpi-card"><div className="kpi-label">Remnants Reused</div><div className="kpi-value">{cutPlan.remnants_reused}</div></div>
                <div className="kpi-card"><div className="kpi-label">New Offcuts</div><div className="kpi-value">{cutPlan.remnants_created}</div></div>
              </div>

              {activeSheet && (
                <section className="card">
                  <div className="row-flex mb-12">
                    <strong>Plan {cutPlan.plan_code} — Sheet #{activeSheet.sheet_index}/{cutPlan.sheets.length}</strong>
                    <span className="spacer" />
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={async () => {
                        if (isTauri()) {
                          await api.confirmCutPlan(cutPlan, cfg?.remnant_default_rack || 'Offcut Stand 1');
                          await reloadAll();
                        }
                        notify('Cut plan confirmed — stock deducted & new offcuts saved!');
                      }}
                    >
                      <CheckCircle2 size={14} /> {t('confirmPlanBtn')}
                    </button>
                  </div>
                  <CuttingMapSvg sheet={activeSheet} monochrome={monoPrint} />
                </section>
              )}
            </>
          )}

          {route === 'inventory' && (
            <>
              <div className="page-header">
                <div>
                  <h1 className="page-title">{t('navInventory')}</h1>
                  <p className="page-subtitle">Double-entry sheet stock, Rack/A-Frame locations, and reusable offcut remnants</p>
                </div>
                <button
                  type="button"
                  className="btn"
                  onClick={async () => {
                    if (!isTauri()) return notify('Open GlassPulse.exe to export inventory Excel');
                    const dest = await pickSaveFile('GlassPulse_Inventory.xlsx', [{ name: 'Excel Workbook', extensions: ['xlsx'] }]);
                    if (!dest) return;
                    await api.exportInventoryXlsx(dest);
                    notify(`Inventory exported: ${dest}`);
                  }}
                >
                  <Download size={14} /> {t('exportExcelBtn')}
                </button>
              </div>
              <div className="tabs">
                <button type="button" className={`tab-btn ${invTab === 'stock' ? 'active' : ''}`} onClick={() => setInvTab('stock')}>{t('stockLedger')}</button>
                <button type="button" className={`tab-btn ${invTab === 'remnants' ? 'active' : ''}`} onClick={() => setInvTab('remnants')}>{t('remnantStock')} ({remnants.length})</button>
                <button type="button" className={`tab-btn ${invTab === 'alerts' ? 'active' : ''}`} onClick={() => setInvTab('alerts')}>{t('lowStockAlerts')} ({lowStockList.length})</button>
              </div>

              {invTab === 'remnants' ? (
                <div className="table-wrap">
                  <table className="gp-table">
                    <thead><tr><th>Remnant ID</th><th>Glass</th><th className="num">Size (mm)</th><th className="num">Sq.Ft</th><th>Rack</th><th>QR</th></tr></thead>
                    <tbody>
                      {remnants.map((r) => (
                        <tr key={r.id}>
                          <td><strong>{r.remnant_code}</strong></td>
                          <td>{r.glass_name}</td>
                          <td className="num">{r.width_mm} × {r.height_mm}</td>
                          <td className="num">{r.sqft.toFixed(2)}</td>
                          <td><span className="badge badge-green">{r.rack_code}</span></td>
                          <td>
                            <button type="button" className="btn btn-sm" onClick={() => handleShowQr(`GP|REM|${r.remnant_code}`, r.remnant_code)}>
                              <QrCode size={14} /> QR
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <div className="table-wrap">
                  <table className="gp-table">
                    <thead><tr><th>Glass</th><th>Brand</th><th>Size</th><th>Rack</th><th className="num">Qty</th><th className="num">Sq.Ft</th><th>Adjust</th><th>Status</th></tr></thead>
                    <tbody>
                      {(invTab === 'alerts' ? lowStockList : inventory).map((i) => (
                        <tr key={i.id}>
                          <td><strong>{i.item_name}</strong></td>
                          <td>{i.brand}</td>
                          <td className="tabular">{i.sheet_size}</td>
                          <td><span className="badge">{i.rack_code || 'Unassigned'}</span></td>
                          <td className="num">{i.qty}</td>
                          <td className="num">{i.total_sqft.toFixed(1)}</td>
                          <td>
                            <div className="row-flex">
                              <button
                                type="button"
                                className="btn btn-sm"
                                onClick={async () => {
                                  if (!isTauri()) {
                                    setInventory((prev) => prev.map((x) => (x.id === i.id ? { ...x, qty: Math.max(0, x.qty - 1) } : x)));
                                    return;
                                  }
                                  try {
                                    await api.adjustInventory(i.id, -1, 'MANUAL', 'UI', 'Quick -1');
                                    await reloadAll();
                                  } catch (e) { notify(String(e)); }
                                }}
                              >
                                -1
                              </button>
                              <button
                                type="button"
                                className="btn btn-sm"
                                onClick={async () => {
                                  if (!isTauri()) {
                                    setInventory((prev) => prev.map((x) => (x.id === i.id ? { ...x, qty: x.qty + 1 } : x)));
                                    return;
                                  }
                                  try {
                                    await api.adjustInventory(i.id, 1, 'INWARD', 'UI', 'Quick +1');
                                    await reloadAll();
                                  } catch (e) { notify(String(e)); }
                                }}
                              >
                                +1
                              </button>
                            </div>
                          </td>
                          <td>
                            <span className={`badge ${i.qty <= 0 ? 'badge-danger' : i.qty <= i.min_qty ? 'badge-warn' : 'badge-green'}`}>
                              {i.qty <= 0 ? 'OUT' : i.qty <= i.min_qty ? 'LOW' : 'IN STOCK'}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}

          {route === 'pdf_vault' && (
            <PdfVaultScreen lang={lang} cfg={cfg} onNotify={notify} onDataChanged={reloadAll} />
          )}

          {route === 'wo' && (
            <WorkOrderScreen lang={lang} orders={orders} cfg={cfg} onNotify={notify} onDataChanged={reloadAll} />
          )}

          {route === 'analytics' && (
            <AnalyticsScreen lang={lang} orders={orders} cutPlan={cutPlan} onNotify={notify} onDataChanged={reloadAll} />
          )}

          {route === 'recovery' && (
            <>
              <div className="page-header">
                <div>
                  <h1 className="page-title">{t('navRecovery')}</h1>
                  <p className="page-subtitle">Daily rolling local backups, Nitomation v4.0 DB migrator, and verified GitHub Releases auto-updater</p>
                </div>
                <div className="row-flex">
                  <button
                    type="button"
                    className="btn"
                    onClick={async () => {
                      if (!isTauri()) return notify('Integrity check runs inside GlassPulse.exe');
                      notify(`SQLite Integrity: ${await api.integrityCheck()}`);
                    }}
                  >
                    <CheckCircle2 size={15} /> Integrity Check
                  </button>
                  <button
                    type="button"
                    className="btn"
                    onClick={async () => {
                      if (isTauri()) {
                        const p = await api.createBackupNow('manual');
                        await reloadAll();
                        notify(`Backup created: ${p}`);
                      } else notify('Backup runs inside GlassPulse.exe');
                    }}
                  >
                    <DatabaseBackup size={15} /> {t('createBackup')}
                  </button>
                  <button type="button" className="btn btn-primary" onClick={handleCheckUpdate}>
                    <RefreshCw size={15} /> {t('checkUpdates')}
                  </button>
                </div>
              </div>

              {updateInfo && (
                <section className="card mb-16">
                  <div className="row-flex">
                    <strong>Latest GitHub Release: v{updateInfo.version}</strong>
                    <span className={`badge ${updateInfo.is_newer ? 'badge-green' : ''}`}>
                      {updateInfo.is_newer ? 'Update Available' : 'Up to Date'}
                    </span>
                    <span className="spacer" />
                    {updateInfo.is_newer && updateInfo.download_url && (
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={updatingBusy}
                        onClick={async () => {
                          setUpdatingBusy(true);
                          notify(
                            lang === 'hi'
                              ? 'अपडेट डाउनलोड और वेरिफ़ाई हो रहा है… कृपया प्रतीक्षा करें।'
                              : 'Downloading and verifying update… please wait.'
                          );
                          try {
                            const msg = await api.downloadAndVerifyUpdate(updateInfo.download_url);
                            notify(msg);
                          } catch (e) {
                            notify(String(e));
                            setUpdatingBusy(false);
                          }
                        }}
                      >
                        <Download size={14} />{' '}
                        {updatingBusy
                          ? lang === 'hi' ? 'इंस्टॉल हो रहा है...' : 'Installing...'
                          : lang === 'hi' ? 'डाउनलोड व ऑटो-इंस्टॉल करें' : 'Download & Auto-Install'}
                      </button>
                    )}
                  </div>
                  <p className="small muted mt-12">{updateInfo.release_notes || 'No release notes.'}</p>
                </section>
              )}

              <section className="card mb-16">
                <strong className="small">Migrate Legacy Nitomation Database (nitcore_v2.db)</strong>
                <div className="row-flex mt-12">
                  <input className="input" style={{ flex: 1 }} placeholder="Path to nitcore_v2.db" value={legacyPath} onChange={(e) => setLegacyPath(e.target.value)} />
                  <button
                    type="button"
                    className="btn"
                    onClick={async () => {
                      const picked = await pickOpenFile([{ name: 'SQLite Database', extensions: ['db', 'sqlite'] }]);
                      if (picked) setLegacyPath(picked);
                    }}
                  >
                    Browse...
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={async () => {
                      if (!isTauri() || !legacyPath) return notify('Select nitcore_v2.db first');
                      try {
                        await api.migrateLegacyDb(legacyPath);
                        await reloadAll();
                        notify('Migration completed cleanly with pre-backup!');
                      } catch (e) { notify(String(e)); }
                    }}
                  >
                    Import Legacy Data
                  </button>
                </div>
              </section>

              <div className="table-wrap">
                <table className="gp-table">
                  <thead><tr><th>Backup File</th><th>Created</th><th className="num">Size</th><th>Restore</th></tr></thead>
                  <tbody>
                    {backups.length === 0 ? (
                      <tr><td colSpan={4} className="muted small">No backups listed yet (created automatically daily in local AppData).</td></tr>
                    ) : (
                      backups.map((b) => (
                        <tr key={b.path}>
                          <td>{b.file_name}</td>
                          <td className="tabular">{b.created_at}</td>
                          <td className="num">{Math.round(b.size_bytes / 1024)} KB</td>
                          <td>
                            <button
                              type="button"
                              className="btn btn-sm"
                              onClick={async () => {
                                if (!isTauri()) return;
                                try {
                                  await api.restoreBackup(b.path);
                                  await reloadAll();
                                  notify(`Restored backup: ${b.file_name}`);
                                } catch (e) { notify(String(e)); }
                              }}
                            >
                              Restore
                            </button>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </>
          )}

          {route === 'settings' && (
            <>
              <section className="card mb-16">
                <div className="page-header">
                  <h1 className="page-title">{t('navSettings')}</h1>
                  <button type="button" className="btn btn-primary" onClick={handleSaveSettings}>
                    {t('saveSettings')}
                  </button>
                </div>
                <div className="form-grid">
                  <div className="field">
                    <label>Language / भाषा</label>
                    <select className="select" value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
                      <option value="hi">हिन्दी (देवनागरी)</option>
                      <option value="en-IN">Indian English</option>
                    </select>
                  </div>
                  <div className="field">
                    <label>Theme / थीम</label>
                    <select className="select" value={theme} onChange={(e) => setTheme(e.target.value as 'light' | 'dark')}>
                      <option value="light">Warm Cream (Light)</option>
                      <option value="dark">Deep Charcoal (Dark)</option>
                    </select>
                  </div>
                </div>
              </section>

              <section className="card">
                <div className="row-flex mb-12">
                  <Lock size={16} aria-hidden="true" />
                  <strong>{lang === 'hi' ? 'ऐप व डेवलपर जानकारी' : 'Application & Developer Info'}</strong>
                  <span className="spacer" />
                  <span className="badge">{t('readOnlyLocked')}</span>
                </div>
                <div className="form-grid">
                  <div className="field">
                    <label>{t('shopNameLabel')}</label>
                    <input
                      className="input"
                      value={LOCKED_SHOP_NAME}
                      readOnly
                      disabled
                      style={{ opacity: 0.78, cursor: 'not-allowed' }}
                    />
                  </div>
                  <div className="field">
                    <label>{t('githubRepoLabel')}</label>
                    <input
                      className="input"
                      value={`https://github.com/${LOCKED_GITHUB_REPO}`}
                      readOnly
                      disabled
                      style={{ opacity: 0.78, cursor: 'not-allowed' }}
                    />
                  </div>
                  <div className="field" style={{ gridColumn: '1 / -1' }}>
                    <label>{t('developerLabel')}</label>
                    <input
                      className="input"
                      value={LOCKED_DEVELOPER_INFO}
                      readOnly
                      disabled
                      style={{ opacity: 0.78, cursor: 'not-allowed' }}
                    />
                  </div>
                </div>
              </section>
            </>
          )}
        </main>
      </div>

      {/* Scoped Liquid Glass Floating Action Button (hidden on Orders table to prevent row overlap) */}
      {route !== 'orders' && (
        <button type="button" className="fab" onClick={() => setShowNewOrder(true)}>
          <Plus size={18} />
          <span>{t('quickAdd').replace('+ ', '')}</span>
        </button>
      )}

      {/* Quick Order Modal */}
      {showNewOrder && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.42)',
            display: 'grid',
            placeItems: 'center',
            zIndex: 80,
          }}
          onClick={() => setShowNewOrder(false)}
        >
          <div className="card" style={{ width: 'min(480px, 92vw)' }} onClick={(e) => e.stopPropagation()}>
            <h2 style={{ marginTop: 0, fontSize: 18 }}>{t('quickAdd')}</h2>
            <div className="form-grid mb-16">
              <div className="field"><label>Order No</label><input className="input" value={noOrderNo} onChange={(e) => setNoOrderNo(e.target.value)} placeholder="JC-2410" /></div>
              <div className="field"><label>Party Name</label><input className="input" value={noParty} onChange={(e) => setNoParty(e.target.value)} placeholder="Sharma Glass" /></div>
              <div className="field"><label>Glass</label><input className="input" value={noGlass} onChange={(e) => setNoGlass(e.target.value)} /></div>
              <div className="field"><label>Qty</label><input className="input tabular" type="number" min="1" value={noQty} onChange={(e) => setNoQty(Number(e.target.value))} /></div>
              <div className="field"><label>Sq.Ft</label><input className="input tabular" type="number" step="0.1" value={noSqft} onChange={(e) => setNoSqft(Number(e.target.value))} /></div>
            </div>
            <div className="row-flex">
              <span className="spacer" />
              <button type="button" className="btn" onClick={() => setShowNewOrder(false)}>Cancel</button>
              <button type="button" className="btn btn-primary" onClick={handleAddNewOrder}>Save Order</button>
            </div>
          </div>
        </div>
      )}

      {/* Full Edit / Modify Order Modal (usable from EVERY stage) */}
      {editingOrder && (
        <EditOrderModal
          order={editingOrder}
          stages={ALL_STAGES}
          lang={lang}
          busy={orderEditBusy}
          onClose={() => setEditingOrder(null)}
          onSave={handleSaveEditedOrder}
          onDelete={(ord) => handleDeleteOrders([ord.id], ord.order_no)}
        />
      )}

      {/* Rich Desktop Right-Click Context Menu (ALL 14 stages) */}
      {ctxMenu && (
        <OrderContextMenu
          x={ctxMenu.x}
          y={ctxMenu.y}
          order={ctxMenu.order}
          selectedCount={selectedOrderIds.length}
          isExpanded={expandedOrderIds.includes(ctxMenu.order.id)}
          stages={ALL_STAGES}
          lang={lang}
          onClose={() => setCtxMenu(null)}
          onEdit={(ord) => setEditingOrder(ord)}
          onToggleSizes={(id) =>
            setExpandedOrderIds((prev) =>
              prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
            )
          }
          onMoveStage={(ids, st) => handleMoveStage(ids, st)}
          onSetPriority={(ord, pr) => handleQuickSetPriority(ord, pr)}
          onSetPolish={(ord, pol) => handleQuickSetPolish(ord, pol)}
          onDuplicate={(ord) => handleDuplicateOrder(ord)}
          onSendOptimizer={(ord) => {
            setOptGlass(ord.glass_name);
            setRoute('optimizer');
            notify(`Loaded ${ord.glass_name} into 2D Optimizer`);
          }}
          onLogBreakage={(ord) => handleLogBreakage(ord)}
          onWhatsappCopy={(ord) => handleWhatsappCopy(ord)}
          onShowQr={(ord) => handleShowQr(`GP|ORD|${ord.order_no}`, `#${ord.order_no} — ${ord.customer_name}`)}
          onOpenPdf={(ord) => {
            if (!isTauri()) return notify('Open GlassPulse.exe to open linked PDF');
            api.openPathInOs(ord.pdf_path).catch((e) => notify(String(e)));
          }}
          onAutoFillSizes={(ord) => handleAutoFillSizes(ord.id)}
          onDelete={(ord) => handleDeleteOrders([ord.id], ord.order_no)}
          onBulkDelete={() => handleDeleteOrders(selectedOrderIds)}
        />
      )}

      {/* In-App Delete Confirmation Modal (replaces unreliable WebView2 window.confirm) */}
      {deleteConfirm && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={lang === 'hi' ? 'डिलीट कन्फ़र्म करें' : 'Confirm Delete'}
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.52)',
            display: 'grid',
            placeItems: 'center',
            zIndex: 140,
            padding: 16,
          }}
          onClick={() => setDeleteConfirm(null)}
        >
          <div
            className="card"
            style={{ width: 'min(420px, 92vw)', borderColor: 'var(--danger-ink)' }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="row-flex mb-12" style={{ color: 'var(--danger-ink)' }}>
              <Trash2 size={18} />
              <strong style={{ fontSize: 16 }}>
                {lang === 'hi' ? 'ऑर्डर डिलीट करें?' : 'Delete Order(s)?'}
              </strong>
            </div>
            <p className="small muted" style={{ marginTop: 0 }}>
              {lang === 'hi'
                ? deleteConfirm.label
                  ? `क्या आप वाकई ऑर्डर #${deleteConfirm.label} को हमेशा के लिए डिलीट करना चाहते हैं?`
                  : `क्या आप वाकई चुने हुए सभी ${deleteConfirm.ids.length} ऑर्डर हमेशा के लिए डिलीट करना चाहते हैं?`
                : deleteConfirm.label
                  ? `Permanently delete order #${deleteConfirm.label}? This action cannot be undone.`
                  : `Permanently delete all ${deleteConfirm.ids.length} selected order(s)? This action cannot be undone.`}
            </p>
            <div className="row-flex" style={{ justifyContent: 'flex-end', gap: 8, marginTop: 16 }}>
              <button type="button" className="btn" onClick={() => setDeleteConfirm(null)}>
                {lang === 'hi' ? 'रद्द करें' : 'Cancel'}
              </button>
              <button
                type="button"
                className="btn btn-danger"
                style={{ fontWeight: 700, borderColor: 'var(--danger-ink)' }}
                onClick={executeDeleteOrders}
              >
                <Trash2 size={14} />{' '}
                {lang === 'hi'
                  ? `हाँ, डिलीट करें (${deleteConfirm.ids.length})`
                  : `Yes, Delete (${deleteConfirm.ids.length})`}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* QR Sticker Preview Modal */}
      {qrSvg && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.45)',
            display: 'grid',
            placeItems: 'center',
            zIndex: 85,
          }}
          onClick={() => setQrSvg(null)}
        >
          <div className="card" style={{ textAlign: 'center', padding: 24 }} onClick={(e) => e.stopPropagation()}>
            <h3 style={{ marginTop: 0 }}>{qrLabel}</h3>
            <div dangerouslySetInnerHTML={{ __html: qrSvg }} style={{ margin: '12px auto' }} />
            <div className="row-flex" style={{ justifyContent: 'center' }}>
              <button type="button" className="btn btn-primary" onClick={() => window.print()}>
                <Printer size={14} /> Print Sticker
              </button>
              <button type="button" className="btn" onClick={() => setQrSvg(null)}>Close</button>
            </div>
          </div>
        </div>
      )}

      {toast && <div className="toast" role="status">{toast}</div>}
    </div>
  );
}
