import React, { useEffect, useMemo, useState } from 'react';
import {
  FileUp,
  FileSpreadsheet,
  CheckSquare,
  Square,
  PlusCircle,
  RefreshCw,
  ChevronDown,
  ChevronRight,
  FolderOpen,
  FolderPlus,
  Sparkles,
  Radar,
  ExternalLink,
  X,
} from 'lucide-react';
import { api, isTauri, pickFolder, pickOpenFile } from '../lib/api';
import type {
  AppConfig,
  CaptureDirsInfo,
  MasterGlassMatch,
  ParsedDocument,
  ParsedGlassSection,
  ParsedPiece,
  PdfVaultItem,
} from '../lib/types';
import type { Lang } from '../i18n/strings';

interface Props {
  lang: Lang;
  cfg: AppConfig | null;
  onNotify: (msg: string) => void;
  onDataChanged: () => Promise<void>;
}

const POLISH_PRESETS = ['RG', 'CEP', 'Half Round', 'Bevel', 'Rough Grind', 'Machine Polish', 'None'];

function mmToInch(mm: number): string {
  if (!mm || mm <= 0) return '-';
  return (mm / 25.4).toFixed(1);
}

function calcSqft(w: number, h: number, qty: number): number {
  if (!w || !h || !qty) return 0;
  return Math.round(((w * h) / 92903.04) * qty * 100) / 100;
}

function parseSectionsJson(raw: string): ParsedGlassSection[] {
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

interface EditablePiece extends ParsedPiece {
  selected: boolean;
  bevel_mm: number;
  frosting: boolean;
  toughening: boolean;
}

interface EditableSection extends Omit<ParsedGlassSection, 'pieces'> {
  selected: boolean;
  edited_glass_name: string;
  edited_polish: string;
  matchInfo: MasterGlassMatch | null;
  pieces: EditablePiece[];
}

export const PdfVaultScreen: React.FC<Props> = ({ lang, cfg, onNotify, onDataChanged }) => {
  const [vault, setVault] = useState<PdfVaultItem[]>([]);
  const [search, setSearch] = useState('');
  const [parsedDoc, setParsedDoc] = useState<ParsedDocument | null>(null);
  const [parsedPath, setParsedPath] = useState('');
  const [editSections, setEditSections] = useState<EditableSection[]>([]);
  const [expandedVaultId, setExpandedVaultId] = useState<number | null>(null);
  const [masterNames, setMasterNames] = useState<string[]>([]);
  const [captureDirs, setCaptureDirs] = useState<CaptureDirsInfo | null>(null);
  const [busy, setBusy] = useState(false);

  const loadVault = async (q = '') => {
    if (!isTauri()) return;
    try {
      setVault(await api.listPdfVault(q, 250));
    } catch (e) {
      onNotify(String(e));
    }
  };

  const loadMeta = async () => {
    if (!isTauri()) return;
    try {
      const [names, dirs] = await Promise.all([
        api.listMasterGlassNames(),
        api.getCaptureDirs(),
      ]);
      setMasterNames(names);
      setCaptureDirs(dirs);
    } catch {
      /* ignore non-fatal init */
    }
  };

  useEffect(() => {
    loadVault('');
    loadMeta();
  }, []);

  // Listen for live background Auto Print Capture events from Rust watcher
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | null = null;
    (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen('glasspulse://pdf-captured', async () => {
          await loadVault(search);
          await onDataChanged();
        });
      } catch {
        /* ignore */
      }
    })();
    return () => {
      if (unlisten) unlisten();
    };
  }, [search]);

  const hydrateEditableSections = async (doc: ParsedDocument) => {
    const built: EditableSection[] = await Promise.all(
      doc.sections.map(async (sec) => {
        let matchInfo: MasterGlassMatch | null = null;
        if (isTauri()) {
          try {
            matchInfo = await api.matchGlassName(sec.glass_name, sec.thickness_mm);
          } catch {
            matchInfo = null;
          }
        }
        return {
          ...sec,
          selected: sec.cut_here_default,
          edited_glass_name: sec.normalized_label || sec.glass_name,
          edited_polish: sec.polish || 'RG',
          matchInfo,
          pieces: sec.pieces.map((p) => ({
            ...p,
            selected: true,
            polish: p.polish || sec.polish || 'RG',
            bevel_mm: 0,
            frosting: false,
            toughening: sec.glass_name.toUpperCase().includes('TOUGHENED') || sec.glass_name.toUpperCase().includes(' TF'),
          })),
        };
      })
    );
    setEditSections(built);
  };

  const handleOpenPdf = async (manualMode = false) => {
    if (!isTauri()) {
      onNotify('Open GlassPulse.exe to pick PDF files from disk.');
      return;
    }
    try {
      const path = await pickOpenFile([{ name: 'PDF Job Cards & Orders', extensions: ['pdf'] }]);
      if (!path) return;
      setBusy(true);
      const doc = await api.parsePdfFile(path, manualMode);
      setParsedDoc(doc);
      setParsedPath(path);
      await hydrateEditableSections(doc);
      await api.savePdfToVault(path, doc, 'PDF Vault Import', false);
      await loadVault(search);
      if (doc.doc_type === 'BLOCKED_PI' || doc.doc_type === 'IMAGE_PDF') {
        onNotify(doc.blocked_reason || `Parsed type: ${doc.doc_type}`);
      } else {
        const totalSizes = doc.sections.reduce((a, s) => a + s.pieces.length, 0);
        onNotify(
          `Parsed & backed up: ${doc.sections.length} glass types · ${totalSizes} sizes · ${doc.total_qty} pcs`
        );
      }
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleReviewVaultItem = async (v: PdfVaultItem) => {
    const secs = parseSectionsJson(v.sections_json);
    if (secs.length === 0) {
      onNotify(lang === 'hi' ? 'इस PDF में पीस साइज़ नहीं हैं।' : 'No piece sizes stored for this PDF.');
      return;
    }
    const reconstructed: ParsedDocument = {
      doc_type: v.doc_type,
      blocked_reason: '',
      order_no: v.order_no,
      customer_name: v.customer_name,
      order_date: v.order_date,
      firm: v.firm,
      glass_summary: v.glass_summary,
      total_qty: v.total_qty,
      total_sqft: v.total_sqft,
      sections: secs,
    };
    setParsedDoc(reconstructed);
    setParsedPath(v.file_path);
    await hydrateEditableSections(reconstructed);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  const handleImportExcel = async () => {
    if (!isTauri()) {
      onNotify('Open GlassPulse.exe to import Excel workbooks.');
      return;
    }
    try {
      const path = await pickOpenFile([{ name: 'Excel Workbooks', extensions: ['xlsx', 'xlsm', 'xls'] }]);
      if (!path) return;
      setBusy(true);
      const res = await api.importExcelIntoDb(path);
      await Promise.all([onDataChanged(), loadMeta()]);
      onNotify(
        `Master Excel loaded (${res.file_name}): +${res.stock_upserted} glass stock names, +${res.orders_added} orders`
      );
      if (parsedDoc) {
        // Re-match current open preview against newly loaded Master Excel!
        setEditSections((prev) =>
          prev.map((s) => ({ ...s }))
        );
        const refreshed = await Promise.all(
          editSections.map(async (s) => ({
            ...s,
            matchInfo: await api.matchGlassName(s.edited_glass_name, s.thickness_mm),
          }))
        );
        setEditSections(refreshed);
      }
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleScanNow = async () => {
    if (!isTauri()) return onNotify('Open GlassPulse.exe to scan watch folders.');
    setBusy(true);
    try {
      const res = await api.runAutoCaptureNow(null);
      await loadVault(search);
      await onDataChanged();
      onNotify(
        lang === 'hi'
          ? `स्कैन पूरा: ${res.newly_captured.length} नए PDF कैप्चर (${res.skipped_existing} पहले से सेव, ${res.skipped_blocked} स्किप)`
          : `Scan complete: ${res.newly_captured.length} new PDFs captured (${res.skipped_existing} existing, ${res.skipped_blocked} skipped)`
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveCaptureConfig = async (patch: Partial<AppConfig>) => {
    if (!isTauri() || !cfg) return;
    try {
      await api.saveConfig({ ...cfg, ...patch });
      await onDataChanged();
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleAddWatchFolder = async () => {
    if (!isTauri() || !cfg) return;
    const dir = await pickFolder();
    if (!dir) return;
    if (cfg.watch_folders.includes(dir)) return onNotify('Folder already watched.');
    await handleSaveCaptureConfig({ watch_folders: [...cfg.watch_folders, dir] });
    onNotify(`Added watch folder: ${dir}`);
  };

  const handleRemoveWatchFolder = async (dir: string) => {
    if (!cfg) return;
    await handleSaveCaptureConfig({ watch_folders: cfg.watch_folders.filter((x) => x !== dir) });
  };

  const handleAutoCorrectAll = () => {
    let fixed = 0;
    setEditSections((prev) =>
      prev.map((sec) => {
        if (sec.matchInfo?.matched_name && sec.matchInfo.matched_name !== sec.edited_glass_name) {
          fixed += 1;
          return { ...sec, edited_glass_name: sec.matchInfo.matched_name };
        }
        return sec;
      })
    );
    onNotify(
      fixed > 0
        ? lang === 'hi'
          ? `${fixed} ग्लास नाम Master Excel से Auto-Correct हो गए!`
          : `Auto-corrected ${fixed} glass name(s) from Master Excel!`
        : lang === 'hi'
          ? 'सभी नाम पहले से मैच हैं या कोई सटीक मैच नहीं मिला।'
          : 'No additional exact Master Excel corrections available.'
    );
  };

  const updateSection = (idx: number, patch: Partial<EditableSection>) => {
    setEditSections((prev) => prev.map((s, i) => (i === idx ? { ...s, ...patch } : s)));
  };

  const updatePiece = (secIdx: number, pIdx: number, patch: Partial<EditablePiece>) => {
    setEditSections((prev) =>
      prev.map((s, i) =>
        i === secIdx
          ? {
              ...s,
              pieces: s.pieces.map((p, j) => (j === pIdx ? { ...p, ...patch } : p)),
            }
          : s
      )
    );
  };

  const handleFeedSelectedToCutting = async () => {
    if (!parsedDoc) return;
    const chosen = editSections
      .filter((s) => s.selected)
      .map((s) => ({
        ...s,
        chosenPieces: s.pieces.filter((p) => p.selected),
      }))
      .filter((s) => s.chosenPieces.length > 0);

    if (chosen.length === 0) {
      onNotify(
        lang === 'hi'
          ? 'कम से कम एक ग्लास सेक्शन और एक Sr No पीस चुनें।'
          : 'Select at least one glass section and one Sr No row first.'
      );
      return;
    }
    setBusy(true);
    try {
      let addedOrders = 0;
      let addedPcs = 0;
      for (const sec of chosen) {
        const qtySum = sec.chosenPieces.reduce((a, p) => a + Math.max(1, p.qty), 0);
        const sqftSum =
          Math.round(
            sec.chosenPieces.reduce(
              (a, p) => a + (p.sqft > 0 ? p.sqft : calcSqft(p.width_mm, p.height_mm, p.qty)),
              0
            ) * 100
          ) / 100;
        await api.addOrder({
          order_no: parsedDoc.order_no || `PDF-${Date.now().toString().slice(-5)}`,
          pi_no: '',
          customer_name: parsedDoc.customer_name || 'Walk-in / PDF Order',
          glass_name: sec.edited_glass_name.trim() || sec.glass_name,
          thickness_mm: sec.thickness_mm,
          qty: qtySum,
          sqft: sqftSum,
          stage: 'PENDING AT CUTTING',
          priority: 'NORMAL',
          polish: sec.edited_polish || 'RG',
          source: 'PDF Vault',
          order_date: parsedDoc.order_date || new Date().toISOString().slice(0, 10),
          farma_alert: sec.farma_alert,
          remarks: sec.cut_here_reason,
          pdf_path: parsedPath,
          is_recut: false,
          parent_order_no: '',
          pieces: sec.chosenPieces.map((p) => ({
            sr: p.sr,
            height_mm: p.height_mm,
            width_mm: p.width_mm,
            qty: Math.max(1, p.qty),
            sqft: p.sqft > 0 ? p.sqft : calcSqft(p.width_mm, p.height_mm, p.qty),
            piece_type: 'BL',
            special: '',
            polish: p.polish || sec.edited_polish || 'RG',
            bevel_mm: p.bevel_mm || 0,
            holes: p.holes || 0,
            cutouts: p.cutouts || 0,
            frosting: !!p.frosting,
            toughening: !!p.toughening,
            remarks: p.remarks || '',
            needs_details: false,
          })),
        });
        addedOrders += 1;
        addedPcs += qtySum;
      }

      if (parsedPath) {
        await api.savePdfToVault(parsedPath, parsedDoc, 'PDF Vault Import', true);
      }
      await onDataChanged();
      await loadVault(search);
      onNotify(
        lang === 'hi'
          ? `${addedOrders} ग्लास सेक्शन (${addedPcs} पीस) कटिंग पेंडिंग में फीड हो गए!`
          : `Fed ${addedOrders} glass section(s) (${addedPcs} pcs) to Pending Cutting!`
      );
      setParsedDoc(null);
      setEditSections([]);
      setParsedPath('');
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const selectedSummary = useMemo(() => {
    let glassTypes = 0;
    let srRows = 0;
    let pcs = 0;
    let sqft = 0;
    let holes = 0;
    let cutouts = 0;
    for (const s of editSections) {
      if (!s.selected) continue;
      const chosen = s.pieces.filter((p) => p.selected);
      if (chosen.length === 0) continue;
      glassTypes += 1;
      srRows += chosen.length;
      for (const p of chosen) {
        pcs += Math.max(1, p.qty);
        sqft += p.sqft > 0 ? p.sqft : calcSqft(p.width_mm, p.height_mm, p.qty);
        holes += p.holes || 0;
        cutouts += p.cutouts || 0;
      }
    }
    return { glassTypes, srRows, pcs, sqft: Math.round(sqft * 100) / 100, holes, cutouts };
  }, [editSections]);

  const pendingReviewItems = useMemo(
    () => vault.filter((v) => v.has_sizes && !v.added_to_cutting),
    [vault]
  );

  return (
    <>
      <datalist id="gp-master-glass-list">
        {masterNames.map((nm) => (
          <option key={nm} value={nm} />
        ))}
      </datalist>
      <datalist id="gp-polish-presets">
        {POLISH_PRESETS.map((p) => (
          <option key={p} value={p} />
        ))}
      </datalist>

      <div className="page-header">
        <div>
          <h1 className="page-title">{lang === 'hi' ? 'PDF वॉल्ट व ऑटो-कैप्चर' : 'PDF Vault & Auto-Capture'}</h1>
          <p className="page-subtitle">
            {lang === 'hi'
              ? 'ऑटो प्रिंट-कैप्चर, स्थायी PDF बैकअप, Glass + Sr No सेलेक्टिव फीड और Master Excel Auto-Correct'
              : 'Auto print capture, permanent PDF backup, selective Glass + Sr No feeding & Master Excel auto-correct'}
          </p>
        </div>
        <div className="row-flex">
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => handleOpenPdf(false)}>
            <FileUp size={15} /> {lang === 'hi' ? 'PDF चुनें और पढ़ें' : 'Open PDF Job Card'}
          </button>
          <button type="button" className="btn" disabled={busy} onClick={handleImportExcel}>
            <FileSpreadsheet size={15} /> {lang === 'hi' ? 'Master Excel लोड करें' : 'Load Master Excel'}
          </button>
        </div>
      </div>

      {/* Auto Print Capture & Permanent Backup Control Card */}
      <section className="card mb-16">
        <div className="row-flex mb-12">
          <Radar size={18} style={{ color: 'var(--accent)' }} />
          <strong>{lang === 'hi' ? 'ऑटो प्रिंट-कैप्चर (Watch Folder)' : 'Auto Print Capture (Watch Folder)'}</strong>
          <span className={`badge ${cfg?.capture_enabled ? 'badge-green' : ''}`}>
            {cfg?.capture_enabled ? (lang === 'hi' ? 'चालू (हर 10s स्कैन)' : 'Active (10s scan)') : (lang === 'hi' ? 'बंद' : 'Paused')}
          </span>
          <span className="badge">{masterNames.length} Master Excel Names</span>
          <span className="spacer" />
          <button type="button" className="btn btn-sm" disabled={busy} onClick={handleScanNow}>
            <RefreshCw size={13} /> {lang === 'hi' ? 'अभी स्कैन करें' : 'Scan Now'}
          </button>
          <button type="button" className="btn btn-sm" onClick={handleAddWatchFolder}>
            <FolderPlus size={13} /> {lang === 'hi' ? 'Watch Folder जोड़ें' : 'Add Watch Folder'}
          </button>
          {captureDirs && (
            <>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => api.openPathInOs(captureDirs.print_capture_dir).catch((e) => onNotify(String(e)))}
              >
                <FolderOpen size={13} /> Capture Folder
              </button>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => api.openPathInOs(captureDirs.backup_dir).catch((e) => onNotify(String(e)))}
              >
                <FolderOpen size={13} /> Backup PDFs
              </button>
            </>
          )}
        </div>
        <div className="row-flex small" style={{ gap: 16 }}>
          <label className="row-flex" style={{ cursor: 'pointer', gap: 6 }}>
            <input
              type="checkbox"
              checked={cfg?.capture_enabled ?? true}
              onChange={(e) => handleSaveCaptureConfig({ capture_enabled: e.target.checked })}
            />
            <span>{lang === 'hi' ? 'ऑटो-कैप्चर चालू रखें' : 'Enable Auto-Capture'}</span>
          </label>
          <label className="row-flex" style={{ cursor: 'pointer', gap: 6 }}>
            <input
              type="checkbox"
              checked={cfg?.capture_auto_add ?? false}
              onChange={(e) => handleSaveCaptureConfig({ capture_auto_add: e.target.checked })}
            />
            <span>
              {lang === 'hi'
                ? 'सीधे कटिंग में ऑटो-फीड करें (बंद रहने पर पहले Glass/Sr No चुनने का रिव्यू दिखेगा)'
                : 'Auto-feed directly to Cutting (OFF = hold in Review Queue to pick Glass & Sr No)'}
            </span>
          </label>
        </div>
        {captureDirs && (
          <div className="small muted" style={{ marginTop: 8 }}>
            <strong>{lang === 'hi' ? 'प्रिंट आउटपुट फ़ोल्डर:' : 'Default Print-to-PDF folder:'}</strong>{' '}
            <code>{captureDirs.print_capture_dir}</code>
            {cfg?.watch_folders && cfg.watch_folders.length > 0 && (
              <div className="row-flex" style={{ marginTop: 6, gap: 6 }}>
                {cfg.watch_folders.map((dir) => (
                  <span key={dir} className="badge" style={{ gap: 6 }}>
                    {dir}
                    <button
                      type="button"
                      style={{ border: 0, background: 'transparent', cursor: 'pointer', padding: 0, display: 'inline-flex' }}
                      onClick={() => handleRemoveWatchFolder(dir)}
                      aria-label={`Remove ${dir}`}
                    >
                      <X size={12} />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>
        )}
      </section>

      {/* Pending Captured PDFs waiting for Selective Feed Review */}
      {pendingReviewItems.length > 0 && !parsedDoc && (
        <section className="card mb-16" style={{ borderColor: 'var(--accent)' }}>
          <div className="row-flex mb-12">
            <strong style={{ color: 'var(--accent)' }}>
              {lang === 'hi'
                ? `रिव्यू के लिए तैयार PDF (${pendingReviewItems.length})`
                : `Captured PDFs Ready for Review (${pendingReviewItems.length})`}
            </strong>
          </div>
          <div className="table-wrap">
            <table className="gp-table">
              <thead>
                <tr>
                  <th>Order #</th>
                  <th>Party</th>
                  <th>Glass Summary</th>
                  <th className="num">Sizes</th>
                  <th className="num">Pcs</th>
                  <th className="num">Sq.Ft</th>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                {pendingReviewItems.slice(0, 8).map((v) => (
                  <tr key={v.id}>
                    <td className="tabular"><strong>#{v.order_no || '-'}</strong></td>
                    <td>{v.customer_name || v.file_name}</td>
                    <td className="small">{v.glass_summary}</td>
                    <td className="num">{v.pieces_count}</td>
                    <td className="num"><strong>{v.total_qty}</strong></td>
                    <td className="num">{v.total_sqft.toFixed(2)}</td>
                    <td>
                      <button type="button" className="btn btn-primary btn-sm" onClick={() => handleReviewVaultItem(v)}>
                        <CheckSquare size={13} /> {lang === 'hi' ? 'चुनें और फीड करें' : 'Review & Feed'}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      {/* Selective Glass + Sr No + Process + Master Excel Editor */}
      {parsedDoc && (
        <section className="card mb-16">
          <div className="row-flex mb-12">
            <div>
              <div className="row-flex" style={{ gap: 8 }}>
                <strong style={{ fontSize: 16 }}>
                  {parsedDoc.order_no ? `#${parsedDoc.order_no}` : 'Parsed PDF'} —{' '}
                  {parsedDoc.customer_name || 'Unknown Party'}
                </strong>
                {parsedDoc.firm && <span className="badge badge-green">{parsedDoc.firm}</span>}
                {parsedDoc.order_date && <span className="badge">{parsedDoc.order_date}</span>}
              </div>
              <div className="small muted">
                {lang === 'hi'
                  ? 'नीचे से चुनें: कौन-कौन से ग्लास, कौन-कौन से Sr No, और पॉलिश/प्रोसेस एडिट करके फीड करें।'
                  : 'Pick exact glass sections & Sr No rows, auto-correct names via Master Excel, and edit polish/process before feeding.'}
              </div>
            </div>
            <span className="spacer" />
            <button type="button" className="btn btn-sm" onClick={handleAutoCorrectAll}>
              <Sparkles size={13} /> {lang === 'hi' ? 'सभी नाम Auto-Correct करें' : 'Auto-Correct All'}
            </button>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() =>
                setEditSections((prev) =>
                  prev.map((s) => ({ ...s, selected: true, pieces: s.pieces.map((p) => ({ ...p, selected: true })) }))
                )
              }
            >
              <CheckSquare size={13} /> {lang === 'hi' ? 'सभी चुनें' : 'Select All'}
            </button>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => setEditSections((prev) => prev.map((s) => ({ ...s, selected: false })))}
            >
              <Square size={13} /> Clear
            </button>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() =>
                setEditSections((prev) =>
                  prev.map((s) => ({ ...s, selected: s.cut_here_default, pieces: s.pieces.map((p) => ({ ...p, selected: true })) }))
                )
              }
            >
              Defaults
            </button>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={busy}
              onClick={handleFeedSelectedToCutting}
            >
              <PlusCircle size={13} />{' '}
              {lang === 'hi' ? 'चुने हुए कटिंग में फीड करें' : 'Feed Selected to Cutting'}
            </button>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => {
                setParsedDoc(null);
                setEditSections([]);
                setParsedPath('');
              }}
            >
              <X size={13} />
            </button>
          </div>

          <div className="summary-strip">
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'चुने गए ग्लास' : 'Selected Glass'}</div>
              <div className="val">{selectedSummary.glassTypes} / {editSections.length}</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'चुने गए Sr No' : 'Selected Sr Rows'}</div>
              <div className="val">{selectedSummary.srRows}</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'कुल पीस (Qty)' : 'Selected Pcs'}</div>
              <div className="val accent">{selectedSummary.pcs} pcs</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'कुल Sq.Ft' : 'Selected Sq.Ft'}</div>
              <div className="val">{selectedSummary.sqft.toFixed(2)} sf</div>
            </div>
            <div className="summary-cell">
              <div className="label">Holes / CO</div>
              <div className="val">{selectedSummary.holes}H / {selectedSummary.cutouts}CO</div>
            </div>
          </div>

          {editSections.length === 0 ? (
            <div className="small muted">
              No glass cutting sections detected ({parsedDoc.blocked_reason || 'try manual check'}).
            </div>
          ) : (
            editSections.map((sec, si) => {
              const selPcs = sec.pieces.filter((p) => p.selected);
              const selQty = selPcs.reduce((a, p) => a + Math.max(1, p.qty), 0);
              const selSqft = selPcs.reduce((a, p) => a + (p.sqft > 0 ? p.sqft : calcSqft(p.width_mm, p.height_mm, p.qty)), 0);
              const matched = sec.matchInfo?.matched_name;
              const isExactMatched = matched && matched.toUpperCase() === sec.edited_glass_name.trim().toUpperCase();
              return (
                <div
                  className="section-block"
                  key={`${sec.glass_name}-${si}`}
                  style={{ opacity: sec.selected ? 1 : 0.62 }}
                >
                  <div className="section-block-hdr">
                    <input
                      type="checkbox"
                      checked={sec.selected}
                      onChange={(e) => updateSection(si, { selected: e.target.checked })}
                      style={{ width: 17, height: 17 }}
                      aria-label={`Include section ${sec.glass_name}`}
                    />
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 250, flex: 1 }}>
                      <div className="row-flex" style={{ gap: 6 }}>
                        <strong className="small">{si + 1}.</strong>
                        <input
                          className="input"
                          list="gp-master-glass-list"
                          style={{ height: 30, fontSize: 13, fontWeight: 600, minWidth: 210, flex: 1 }}
                          value={sec.edited_glass_name}
                          onChange={(e) => updateSection(si, { edited_glass_name: e.target.value })}
                          title="Edit or pick from Master Excel list"
                        />
                        {matched && !isExactMatched && (
                          <button
                            type="button"
                            className="btn btn-sm"
                            style={{ height: 28, fontSize: 11 }}
                            onClick={() => updateSection(si, { edited_glass_name: matched })}
                            title={`Match confidence ${sec.matchInfo?.confidence}%`}
                          >
                            <Sparkles size={11} /> Use: {matched}
                          </button>
                        )}
                      </div>
                      <div className="row-flex small muted" style={{ gap: 6 }}>
                        <span>PDF: {sec.glass_name}</span>
                        {isExactMatched && <span className="badge badge-green">Excel Matched ✓</span>}
                        {!matched && <span className="badge badge-warn">Manual / Pick from Excel</span>}
                      </div>
                    </div>

                    <div className="row-flex" style={{ gap: 6 }}>
                      <input
                        className="input"
                        list="gp-polish-presets"
                        style={{ height: 30, width: 110, fontSize: 12 }}
                        value={sec.edited_polish}
                        onChange={(e) => updateSection(si, { edited_polish: e.target.value })}
                        placeholder="Polish"
                        title="Section polish"
                      />
                      <button
                        type="button"
                        className="btn btn-sm"
                        style={{ height: 28, fontSize: 11 }}
                        onClick={() =>
                          updateSection(si, {
                            pieces: sec.pieces.map((p) => ({ ...p, polish: sec.edited_polish })),
                          })
                        }
                      >
                        Apply Polish
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm"
                        style={{ height: 28, fontSize: 11 }}
                        onClick={() =>
                          updateSection(si, { pieces: sec.pieces.map((p) => ({ ...p, selected: true })) })
                        }
                      >
                        All Sr
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm"
                        style={{ height: 28, fontSize: 11 }}
                        onClick={() =>
                          updateSection(si, { pieces: sec.pieces.map((p) => ({ ...p, selected: false })) })
                        }
                      >
                        None
                      </button>
                    </div>
                  </div>

                  <div style={{ padding: 10 }}>
                    <div className="sub-table-wrap">
                      <table className="gp-subtable" style={{ minWidth: 880 }}>
                        <thead>
                          <tr>
                            <th style={{ width: 34 }}>Use</th>
                            <th style={{ width: 46 }}>Sr</th>
                            <th className="num">Width (mm)</th>
                            <th className="num">Height (mm)</th>
                            <th className="num">Inch (W×H)</th>
                            <th className="num">Qty</th>
                            <th className="num">Sq.Ft</th>
                            <th>Polish</th>
                            <th className="num">Bevel mm</th>
                            <th className="num">Hole</th>
                            <th className="num">CO</th>
                            <th>Frost</th>
                            <th>Tough</th>
                            <th>Remark</th>
                          </tr>
                        </thead>
                        <tbody>
                          {sec.pieces.map((p, pi) => (
                            <tr key={`${p.sr}-${pi}`} style={{ opacity: p.selected ? 1 : 0.45 }}>
                              <td>
                                <input
                                  type="checkbox"
                                  checked={p.selected}
                                  onChange={(e) => updatePiece(si, pi, { selected: e.target.checked })}
                                  aria-label={`Select Sr ${p.sr}`}
                                />
                              </td>
                              <td className="tabular"><strong>{p.sr}</strong></td>
                              <td className="num">{Math.round(p.width_mm)}</td>
                              <td className="num">{Math.round(p.height_mm)}</td>
                              <td className="num muted">
                                {mmToInch(p.width_mm)}×{mmToInch(p.height_mm)}"
                              </td>
                              <td className="num"><strong>{p.qty}</strong></td>
                              <td className="num">{(p.sqft || calcSqft(p.width_mm, p.height_mm, p.qty)).toFixed(2)}</td>
                              <td>
                                <input
                                  className="input"
                                  list="gp-polish-presets"
                                  style={{ height: 26, width: 84, fontSize: 11.5, padding: '0 6px' }}
                                  value={p.polish}
                                  onChange={(e) => updatePiece(si, pi, { polish: e.target.value })}
                                />
                              </td>
                              <td className="num">
                                <input
                                  className="input tabular"
                                  type="number"
                                  min="0"
                                  step="1"
                                  style={{ height: 26, width: 52, fontSize: 11.5, padding: '0 4px' }}
                                  value={p.bevel_mm}
                                  onChange={(e) => updatePiece(si, pi, { bevel_mm: Number(e.target.value) || 0 })}
                                />
                              </td>
                              <td className="num">
                                <input
                                  className="input tabular"
                                  type="number"
                                  min="0"
                                  style={{ height: 26, width: 46, fontSize: 11.5, padding: '0 4px' }}
                                  value={p.holes}
                                  onChange={(e) => updatePiece(si, pi, { holes: Number(e.target.value) || 0 })}
                                />
                              </td>
                              <td className="num">
                                <input
                                  className="input tabular"
                                  type="number"
                                  min="0"
                                  style={{ height: 26, width: 46, fontSize: 11.5, padding: '0 4px' }}
                                  value={p.cutouts}
                                  onChange={(e) => updatePiece(si, pi, { cutouts: Number(e.target.value) || 0 })}
                                />
                              </td>
                              <td style={{ textAlign: 'center' }}>
                                <input
                                  type="checkbox"
                                  checked={p.frosting}
                                  onChange={(e) => updatePiece(si, pi, { frosting: e.target.checked })}
                                />
                              </td>
                              <td style={{ textAlign: 'center' }}>
                                <input
                                  type="checkbox"
                                  checked={p.toughening}
                                  onChange={(e) => updatePiece(si, pi, { toughening: e.target.checked })}
                                />
                              </td>
                              <td>
                                <input
                                  className="input"
                                  style={{ height: 26, minWidth: 96, fontSize: 11.5, padding: '0 6px' }}
                                  value={p.remarks}
                                  onChange={(e) => updatePiece(si, pi, { remarks: e.target.value })}
                                />
                              </td>
                            </tr>
                          ))}
                        </tbody>
                        <tfoot>
                          <tr>
                            <td colSpan={5}>
                              Selected: {selPcs.length} / {sec.pieces.length} sizes
                            </td>
                            <td className="num">{selQty} pcs</td>
                            <td className="num">{selSqft.toFixed(2)}</td>
                            <td colSpan={7}></td>
                          </tr>
                        </tfoot>
                      </table>
                    </div>
                  </div>
                </div>
              );
            })
          )}
        </section>
      )}

      {/* Searchable Backed-up PDF Vault Table */}
      <section className="card">
        <div className="row-flex mb-12">
          <strong>{lang === 'hi' ? 'सेव किए गए PDF बैकअप रिकॉर्ड्स' : 'Saved PDF Backup Vault'} ({vault.length})</strong>
          <span className="spacer" />
          <input
            className="input"
            style={{ width: 240, height: 32 }}
            placeholder={lang === 'hi' ? 'Order #, Party, Glass खोजें...' : 'Search order #, party, glass...'}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && loadVault(search)}
          />
          <button type="button" className="btn btn-sm" onClick={() => loadVault(search)}>
            <RefreshCw size={13} /> Refresh
          </button>
        </div>

        <div className="table-wrap">
          <table className="gp-table">
            <thead>
              <tr>
                <th style={{ width: 42 }}></th>
                <th>Order # &amp; Date</th>
                <th>Firm</th>
                <th>{lang === 'hi' ? 'पार्टी नाम' : 'Party'}</th>
                <th>{lang === 'hi' ? 'ग्लास नाम' : 'Glass Names'}</th>
                <th className="num">Sizes</th>
                <th className="num">Pcs</th>
                <th className="num">Sq.Ft</th>
                <th>Status</th>
                <th>Backup / Feed</th>
              </tr>
            </thead>
            <tbody>
              {vault.length === 0 ? (
                <tr>
                  <td colSpan={10} className="small muted" style={{ textAlign: 'center', padding: 20 }}>
                    No PDFs captured yet. Print to the Watch Folder or click "Open PDF Job Card".
                  </td>
                </tr>
              ) : (
                vault.map((v) => {
                  const isOpen = expandedVaultId === v.id;
                  const secs = isOpen ? parseSectionsJson(v.sections_json) : [];
                  return (
                    <React.Fragment key={v.id}>
                      <tr>
                        <td>
                          <button
                            type="button"
                            className="btn btn-sm"
                            style={{ padding: '0 6px', height: 26 }}
                            onClick={() => setExpandedVaultId(isOpen ? null : v.id)}
                            aria-label={`Toggle details for ${v.order_no}`}
                          >
                            {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                          </button>
                        </td>
                        <td className="tabular">
                          <strong>#{v.order_no || '-'}</strong>
                          <div className="small muted">{v.order_date || '-'}</div>
                        </td>
                        <td>{v.firm ? <span className="badge">{v.firm}</span> : '-'}</td>
                        <td>
                          <strong>{v.customer_name || v.file_name}</strong>
                          <div className="small muted">{v.source}</div>
                        </td>
                        <td className="small">{v.glass_summary || '-'}</td>
                        <td className="num">{v.pieces_count}</td>
                        <td className="num"><strong>{v.total_qty}</strong></td>
                        <td className="num">{v.total_sqft.toFixed(2)}</td>
                        <td>
                          <span className={`badge ${v.added_to_cutting ? 'badge-green' : 'badge-warn'}`}>
                            {v.added_to_cutting ? 'In Cutting' : 'Review'}
                          </span>
                        </td>
                        <td>
                          <div className="row-flex" style={{ gap: 5, flexWrap: 'nowrap' }}>
                            <button
                              type="button"
                              className="btn btn-sm"
                              title={lang === 'hi' ? 'बैकअप PDF खोलें' : 'Open backup PDF'}
                              onClick={() => api.openPathInOs(v.file_path).catch((e) => onNotify(String(e)))}
                            >
                              <ExternalLink size={12} /> PDF
                            </button>
                            {v.has_sizes && (
                              <button
                                type="button"
                                className="btn btn-sm"
                                title={lang === 'hi' ? 'ग्लास / Sr No चुनकर फीड करें' : 'Review & feed'}
                                onClick={() => handleReviewVaultItem(v)}
                              >
                                <PlusCircle size={12} /> Feed
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>
                      {isOpen && (
                        <tr>
                          <td colSpan={10} style={{ padding: 12, background: 'var(--surface-subtle)' }}>
                            {secs.map((sec, si) => (
                              <div className="section-block" key={`${v.id}-${si}`}>
                                <div className="section-block-hdr">
                                  <strong>{si + 1}. {sec.normalized_label || sec.glass_name}</strong>
                                  <span className="small muted">{sec.glass_name}</span>
                                  <span className="badge">{sec.pieces.length} sizes</span>
                                  <span className="badge badge-green">{sec.total_qty} pcs</span>
                                  <span className="badge">{sec.total_sqft.toFixed(2)} sq.ft</span>
                                </div>
                                <div style={{ padding: 8 }}>
                                  <div className="sub-table-wrap">
                                    <table className="gp-subtable">
                                      <thead>
                                        <tr>
                                          <th style={{ width: 46 }}>Sr</th>
                                          <th className="num">W (mm)</th>
                                          <th className="num">H (mm)</th>
                                          <th className="num">Inch</th>
                                          <th className="num">Qty</th>
                                          <th className="num">Sq.Ft</th>
                                          <th>Polish</th>
                                          <th className="num">Hole</th>
                                          <th className="num">CO</th>
                                          <th>Remark</th>
                                        </tr>
                                      </thead>
                                      <tbody>
                                        {sec.pieces.map((p, pi) => (
                                          <tr key={`${p.sr}-${pi}`}>
                                            <td className="tabular"><strong>{p.sr}</strong></td>
                                            <td className="num">{Math.round(p.width_mm)}</td>
                                            <td className="num">{Math.round(p.height_mm)}</td>
                                            <td className="num muted">{mmToInch(p.width_mm)}×{mmToInch(p.height_mm)}"</td>
                                            <td className="num"><strong>{p.qty}</strong></td>
                                            <td className="num">{(p.sqft || 0).toFixed(2)}</td>
                                            <td>{p.polish || sec.polish || '-'}</td>
                                            <td className="num">{p.holes || 0}</td>
                                            <td className="num">{p.cutouts || 0}</td>
                                            <td className="small">{p.remarks || '-'}</td>
                                          </tr>
                                        ))}
                                      </tbody>
                                    </table>
                                  </div>
                                </div>
                              </div>
                            ))}
                          </td>
                        </tr>
                      )}
                    </React.Fragment>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
};
