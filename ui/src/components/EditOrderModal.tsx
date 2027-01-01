import React, { useEffect, useMemo, useState } from 'react';
import { Plus, Trash2, X, Save, Sparkles } from 'lucide-react';
import { api, isTauri } from '../lib/api';
import type { MasterGlassMatch, Order } from '../lib/types';
import type { Lang } from '../i18n/strings';

export interface StageOption {
  key: string;
  group: 'PENDING' | 'PROCESSING' | 'READY' | 'CLOSED';
  labelHi: string;
  labelEn: string;
}

export interface EditablePieceRow {
  sr: string;
  width_mm: number;
  height_mm: number;
  qty: number;
  piece_type: string;
  special: string;
  polish: string;
  bevel_mm: number;
  holes: number;
  cutouts: number;
  frosting: boolean;
  toughening: boolean;
  remarks: string;
  needs_details: boolean;
}

export interface EditOrderPayload {
  order_id: number;
  order_no: string;
  customer_name: string;
  glass_name: string;
  thickness_mm: number;
  qty: number;
  sqft: number;
  stage: string;
  priority: string;
  polish: string;
  farma_alert: string;
  remarks: string;
  pieces: (EditablePieceRow & { sqft: number })[];
  sync_piece_stages: boolean;
}

interface Props {
  order: Order;
  stages: StageOption[];
  lang: Lang;
  busy?: boolean;
  onClose: () => void;
  onSave: (payload: EditOrderPayload) => Promise<void>;
  onDelete: (order: Order) => Promise<void>;
}

const MM2_TO_SQFT = 92903.04;
const POLISH_PRESETS = ['RG', 'CEP', 'Half Round', 'Bevel', 'Rough Grind', 'Machine Polish', 'None'];
const PIECE_TYPES = ['BL', 'SH', 'RM', 'FG', 'DR'];

function calcPieceSqft(w: number, h: number, q: number): number {
  const area = (Math.max(0, w) * Math.max(0, h)) / MM2_TO_SQFT;
  return Math.round(area * Math.max(1, q) * 100) / 100;
}

export const EditOrderModal: React.FC<Props> = ({
  order,
  stages,
  lang,
  busy = false,
  onClose,
  onSave,
  onDelete,
}) => {
  const [orderNo, setOrderNo] = useState(order.order_no);
  const [customerName, setCustomerName] = useState(order.customer_name);
  const [glassName, setGlassName] = useState(order.glass_name);
  const [thicknessMm, setThicknessMm] = useState(order.thickness_mm || 6);
  const [stage, setStage] = useState(order.stage);
  const [priority, setPriority] = useState(order.priority || 'NORMAL');
  const [polish, setPolish] = useState(order.polish || 'CEP');
  const [farmaAlert, setFarmaAlert] = useState(order.farma_alert || '');
  const [remarks, setRemarks] = useState(order.remarks || '');
  const [manualQty, setManualQty] = useState(order.qty);
  const [manualSqft, setManualSqft] = useState(order.sqft);
  const [syncPieceStages, setSyncPieceStages] = useState(false);

  // Master Excel Glass Name suggestions & strict matcher
  const [masterNames, setMasterNames] = useState<string[]>([]);
  const [glassMatch, setGlassMatch] = useState<MasterGlassMatch | null>(null);

  const [pieces, setPieces] = useState<EditablePieceRow[]>(() =>
    (order.pieces || []).map((p) => ({
      sr: p.sr,
      width_mm: p.width_mm,
      height_mm: p.height_mm,
      qty: p.qty,
      piece_type: p.piece_type || 'BL',
      special: p.special || '',
      polish: p.polish || order.polish || 'CEP',
      bevel_mm: p.bevel_mm || 0,
      holes: p.holes || 0,
      cutouts: p.cutouts || 0,
      frosting: !!p.frosting,
      toughening: !!p.toughening,
      remarks: p.remarks || '',
      needs_details: !!p.needs_details,
    }))
  );

  useEffect(() => {
    if (!isTauri()) return;
    api.listMasterGlassNames().then(setMasterNames).catch(() => {});
  }, []);

  useEffect(() => {
    if (!isTauri() || !glassName.trim()) {
      setGlassMatch(null);
      return;
    }
    const timer = window.setTimeout(() => {
      api
        .matchGlassName(glassName, Number(thicknessMm) || 0)
        .then(setGlassMatch)
        .catch(() => setGlassMatch(null));
    }, 180);
    return () => window.clearTimeout(timer);
  }, [glassName, thicknessMm]);

  const totals = useMemo(() => {
    if (pieces.length === 0) {
      return { qty: Math.max(0, manualQty), sqft: Math.round(Math.max(0, manualSqft) * 100) / 100 };
    }
    const q = pieces.reduce((acc, p) => acc + Math.max(1, Number(p.qty) || 1), 0);
    const sf = pieces.reduce((acc, p) => acc + calcPieceSqft(p.width_mm, p.height_mm, p.qty), 0);
    return { qty: q, sqft: Math.round(sf * 100) / 100 };
  }, [pieces, manualQty, manualSqft]);

  const updatePiece = <K extends keyof EditablePieceRow>(
    idx: number,
    key: K,
    value: EditablePieceRow[K]
  ) => {
    setPieces((prev) => prev.map((row, i) => (i === idx ? { ...row, [key]: value } : row)));
  };

  const handleAddPiece = () => {
    setPieces((prev) => [
      ...prev,
      {
        sr: String(prev.length + 1),
        width_mm: 600,
        height_mm: 900,
        qty: 1,
        piece_type: 'BL',
        special: '',
        polish: polish || 'CEP',
        bevel_mm: 0,
        holes: 0,
        cutouts: 0,
        frosting: false,
        toughening: false,
        remarks: '',
        needs_details: false,
      },
    ]);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    await onSave({
      order_id: order.id,
      order_no: orderNo.trim(),
      customer_name: customerName.trim(),
      glass_name: glassName.trim(),
      thickness_mm: Number(thicknessMm) || 0,
      qty: totals.qty,
      sqft: totals.sqft,
      stage,
      priority,
      polish: polish.trim(),
      farma_alert: farmaAlert.trim(),
      remarks: remarks.trim(),
      pieces: pieces.map((p) => ({
        ...p,
        qty: Math.max(1, Number(p.qty) || 1),
        sqft: calcPieceSqft(p.width_mm, p.height_mm, p.qty),
      })),
      sync_piece_stages: syncPieceStages,
    });
  };

  const pendingStages = stages.filter((s) => s.group === 'PENDING');
  const processingStages = stages.filter((s) => s.group === 'PROCESSING');
  const readyStages = stages.filter((s) => s.group === 'READY');
  const closedStages = stages.filter((s) => s.group === 'CLOSED');
  const exactMatched =
    glassMatch?.matched_name &&
    glassMatch.matched_name.toUpperCase() === glassName.trim().toUpperCase();

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={lang === 'hi' ? 'ऑर्डर एडिट करें' : 'Edit Order'}
      style={{
        position: 'fixed',
        inset: 0,
        background: 'rgba(0,0,0,0.46)',
        display: 'grid',
        placeItems: 'center',
        zIndex: 90,
        padding: 16,
      }}
      onClick={onClose}
    >
      <datalist id="edit-master-glass-list">
        {masterNames.map((nm) => (
          <option key={nm} value={nm} />
        ))}
      </datalist>
      <datalist id="edit-polish-presets">
        {POLISH_PRESETS.map((p) => (
          <option key={p} value={p} />
        ))}
      </datalist>

      <form
        className="card"
        style={{
          width: 'min(1040px, 96vw)',
          maxHeight: '92vh',
          overflowY: 'auto',
          display: 'flex',
          flexDirection: 'column',
          gap: 14,
        }}
        onClick={(e) => e.stopPropagation()}
        onSubmit={handleSubmit}
      >
        <div className="row-flex">
          <div>
            <h2 style={{ margin: 0, fontSize: 18 }}>
              {lang === 'hi' ? `ऑर्डर संशोधित करें: #${order.order_no}` : `Edit Order: #${order.order_no}`}
            </h2>
            <div className="small muted">
              {lang === 'hi'
                ? 'Master Excel से ग्लास नाम मैच/Auto-Correct करें और Polish, Bevel, Hole, CO, Frost, Toughen कभी भी बदलें।'
                : 'Auto-correct glass names from Master Excel & edit Polish, Bevel, Holes, CO, Frosting, or Toughening anytime.'}
            </div>
          </div>
          <span className="spacer" />
          <button type="button" className="btn btn-sm" onClick={onClose} aria-label="Close">
            <X size={15} />
          </button>
        </div>

        <div className="form-grid">
          <div className="field">
            <label>Order #</label>
            <input className="input" required value={orderNo} onChange={(e) => setOrderNo(e.target.value)} />
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'पार्टी का नाम' : 'Party Name'}</label>
            <input className="input" required value={customerName} onChange={(e) => setCustomerName(e.target.value)} />
          </div>
          <div className="field" style={{ gridColumn: 'span 2' }}>
            <label>
              {lang === 'hi' ? 'ग्लास नाम (Master Excel से चुनें या लिखें)' : 'Glass Name (Pick from Master Excel or type)'}
            </label>
            <div className="row-flex" style={{ gap: 6 }}>
              <input
                className="input"
                list="edit-master-glass-list"
                required
                style={{ flex: 1 }}
                value={glassName}
                onChange={(e) => setGlassName(e.target.value)}
              />
              {glassMatch?.matched_name && !exactMatched && (
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => setGlassName(glassMatch.matched_name!)}
                  title={`Match confidence ${glassMatch.confidence}%`}
                >
                  <Sparkles size={12} /> {glassMatch.matched_name}
                </button>
              )}
              {exactMatched && <span className="badge badge-green">Excel Matched ✓</span>}
            </div>
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'मोटाई (mm)' : 'Thickness (mm)'}</label>
            <input
              className="input tabular"
              type="number"
              step="0.5"
              min="0"
              value={thicknessMm}
              onChange={(e) => setThicknessMm(Number(e.target.value))}
            />
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'स्टेज (सभी 14)' : 'Stage (All 14)'}</label>
            <select className="select" value={stage} onChange={(e) => setStage(e.target.value)}>
              <optgroup label={lang === 'hi' ? '1. कटिंग पेंडिंग' : '1. Pending at Cutting'}>
                {pendingStages.map((s) => (
                  <option key={s.key} value={s.key}>
                    {lang === 'hi' ? `${s.labelHi} (${s.key})` : s.labelEn}
                  </option>
                ))}
              </optgroup>
              <optgroup label={lang === 'hi' ? '2. प्रोसेसिंग' : '2. Processing'}>
                {processingStages.map((s) => (
                  <option key={s.key} value={s.key}>
                    {lang === 'hi' ? `${s.labelHi} (${s.key})` : s.labelEn}
                  </option>
                ))}
              </optgroup>
              <optgroup label={lang === 'hi' ? '3. तैयार (Ready)' : '3. Ready'}>
                {readyStages.map((s) => (
                  <option key={s.key} value={s.key}>
                    {lang === 'hi' ? `${s.labelHi} (${s.key})` : s.labelEn}
                  </option>
                ))}
              </optgroup>
              <optgroup label={lang === 'hi' ? '4. बंद / डिस्पैच' : '4. Closed'}>
                {closedStages.map((s) => (
                  <option key={s.key} value={s.key}>
                    {lang === 'hi' ? `${s.labelHi} (${s.key})` : s.labelEn}
                  </option>
                ))}
              </optgroup>
            </select>
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'प्राथमिकता' : 'Priority'}</label>
            <select className="select" value={priority} onChange={(e) => setPriority(e.target.value)}>
              <option value="NORMAL">NORMAL</option>
              <option value="URGENT">URGENT</option>
              <option value="REMAKE">REMAKE</option>
            </select>
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'पॉलिश (Order)' : 'Polish (Order)'}</label>
            <div className="row-flex" style={{ gap: 4 }}>
              <input
                className="input"
                list="edit-polish-presets"
                style={{ flex: 1, minWidth: 90 }}
                value={polish}
                onChange={(e) => setPolish(e.target.value)}
              />
              {pieces.length > 0 && (
                <button
                  type="button"
                  className="btn btn-sm"
                  title="Apply to all piece rows"
                  onClick={() => setPieces((prev) => prev.map((r) => ({ ...r, polish })))}
                >
                  All
                </button>
              )}
            </div>
          </div>
          <div className="field">
            <label>{lang === 'hi' ? 'फरमा अलर्ट' : 'Farma Alert'}</label>
            <input
              className="input"
              value={farmaAlert}
              onChange={(e) => setFarmaAlert(e.target.value)}
              placeholder="Arch / Template"
            />
          </div>
          <div className="field">
            <label>Total Qty (pcs)</label>
            <input
              className="input tabular"
              type="number"
              min="0"
              value={pieces.length > 0 ? totals.qty : manualQty}
              disabled={pieces.length > 0}
              onChange={(e) => setManualQty(Number(e.target.value))}
            />
          </div>
          <div className="field">
            <label>Total Sq.Ft</label>
            <input
              className="input tabular"
              type="number"
              step="0.01"
              min="0"
              value={pieces.length > 0 ? totals.sqft : manualSqft}
              disabled={pieces.length > 0}
              onChange={(e) => setManualSqft(Number(e.target.value))}
            />
          </div>
          <div className="field" style={{ gridColumn: '1 / -1' }}>
            <label>{lang === 'hi' ? 'रिमार्क्स / नोट्स' : 'Remarks / Notes'}</label>
            <input
              className="input"
              value={remarks}
              onChange={(e) => setRemarks(e.target.value)}
              placeholder={lang === 'hi' ? 'डिलीवरी या कटिंग नोट...' : 'Delivery or cutting notes...'}
            />
          </div>
        </div>

        <label className="row-flex small" style={{ cursor: 'pointer' }}>
          <input
            type="checkbox"
            checked={syncPieceStages}
            onChange={(e) => setSyncPieceStages(e.target.checked)}
          />
          <span>
            {lang === 'hi'
              ? 'सभी पीस का स्टेज भी ऑर्डर के नए स्टेज पर सेट करें'
              : 'Sync all individual piece stages to this order stage'}
          </span>
        </label>

        <div className="row-flex" style={{ borderTop: '1px solid var(--border)', paddingTop: 12 }}>
          <strong className="small">
            {lang === 'hi'
              ? `पीस व प्रोसेस विवरण (${pieces.length} रो)`
              : `Pieces & Process Specs (${pieces.length} rows)`}
          </strong>
          <span className="spacer" />
          <button type="button" className="btn btn-sm" onClick={handleAddPiece}>
            <Plus size={13} /> {lang === 'hi' ? 'पीस जोड़ें' : 'Add Piece'}
          </button>
        </div>

        {pieces.length > 0 ? (
          <div className="sub-table-wrap" style={{ maxHeight: 300, overflowY: 'auto' }}>
            <table className="gp-subtable" style={{ minWidth: 960 }}>
              <thead>
                <tr>
                  <th style={{ width: 52 }}>Sr</th>
                  <th style={{ width: 64 }}>Type</th>
                  <th>W (mm)</th>
                  <th>H (mm)</th>
                  <th style={{ width: 62 }}>Qty</th>
                  <th>Polish</th>
                  <th style={{ width: 62 }}>Bevel</th>
                  <th style={{ width: 56 }}>Hole</th>
                  <th style={{ width: 56 }}>CO</th>
                  <th>Frost</th>
                  <th>Tough</th>
                  <th>Remarks</th>
                  <th className="num">Sq.Ft</th>
                  <th style={{ width: 40 }}></th>
                </tr>
              </thead>
              <tbody>
                {pieces.map((p, idx) => (
                  <tr key={`${p.sr}-${idx}`}>
                    <td>
                      <input
                        className="input"
                        style={{ height: 28, width: 44, padding: '0 5px' }}
                        value={p.sr}
                        onChange={(e) => updatePiece(idx, 'sr', e.target.value)}
                      />
                    </td>
                    <td>
                      <select
                        className="select"
                        style={{ height: 28, width: 58, padding: '0 4px', fontSize: 11.5 }}
                        value={p.piece_type}
                        onChange={(e) => updatePiece(idx, 'piece_type', e.target.value)}
                      >
                        {PIECE_TYPES.map((pt) => (
                          <option key={pt} value={pt}>{pt}</option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 72, padding: '0 5px' }}
                        type="number"
                        min="1"
                        value={p.width_mm}
                        onChange={(e) => updatePiece(idx, 'width_mm', Number(e.target.value))}
                      />
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 72, padding: '0 5px' }}
                        type="number"
                        min="1"
                        value={p.height_mm}
                        onChange={(e) => updatePiece(idx, 'height_mm', Number(e.target.value))}
                      />
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 52, padding: '0 5px' }}
                        type="number"
                        min="1"
                        value={p.qty}
                        onChange={(e) => updatePiece(idx, 'qty', Number(e.target.value))}
                      />
                    </td>
                    <td>
                      <input
                        className="input"
                        list="edit-polish-presets"
                        style={{ height: 28, width: 92, padding: '0 5px', fontSize: 11.5 }}
                        value={p.polish}
                        onChange={(e) => updatePiece(idx, 'polish', e.target.value)}
                      />
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 52, padding: '0 4px' }}
                        type="number"
                        min="0"
                        step="1"
                        value={p.bevel_mm}
                        onChange={(e) => updatePiece(idx, 'bevel_mm', Number(e.target.value))}
                      />
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 48, padding: '0 4px' }}
                        type="number"
                        min="0"
                        value={p.holes}
                        onChange={(e) => updatePiece(idx, 'holes', Number(e.target.value))}
                      />
                    </td>
                    <td>
                      <input
                        className="input tabular"
                        style={{ height: 28, width: 48, padding: '0 4px' }}
                        type="number"
                        min="0"
                        value={p.cutouts}
                        onChange={(e) => updatePiece(idx, 'cutouts', Number(e.target.value))}
                      />
                    </td>
                    <td style={{ textAlign: 'center' }}>
                      <input
                        type="checkbox"
                        checked={p.frosting}
                        onChange={(e) => updatePiece(idx, 'frosting', e.target.checked)}
                      />
                    </td>
                    <td style={{ textAlign: 'center' }}>
                      <input
                        type="checkbox"
                        checked={p.toughening}
                        onChange={(e) => updatePiece(idx, 'toughening', e.target.checked)}
                      />
                    </td>
                    <td>
                      <input
                        className="input"
                        style={{ height: 28, minWidth: 100, padding: '0 5px', fontSize: 11.5 }}
                        value={p.remarks}
                        onChange={(e) => updatePiece(idx, 'remarks', e.target.value)}
                      />
                    </td>
                    <td className="num tabular">{calcPieceSqft(p.width_mm, p.height_mm, p.qty).toFixed(2)}</td>
                    <td>
                      <button
                        type="button"
                        className="btn btn-sm btn-danger"
                        style={{ padding: '0 7px' }}
                        onClick={() => setPieces((prev) => prev.filter((_, i) => i !== idx))}
                        title={lang === 'hi' ? 'पीस हटाएँ' : 'Remove piece'}
                      >
                        <Trash2 size={12} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="small muted">
            {lang === 'hi'
              ? 'इस ऑर्डर में अलग से पीस साइज नहीं हैं — Qty / Sq.Ft ऊपर सीधे बदल सकते हैं या "+ पीस जोड़ें" दबाएं।'
              : 'No individual piece rows yet — edit Qty / Sq.Ft above directly or click "Add Piece".'}
          </div>
        )}

        <div className="row-flex" style={{ borderTop: '1px solid var(--border)', paddingTop: 12 }}>
          <button
            type="button"
            className="btn btn-danger"
            disabled={busy}
            onClick={async () => {
              await onDelete(order);
            }}
          >
            <Trash2 size={14} /> {lang === 'hi' ? 'ऑर्डर डिलीट करें' : 'Delete Order'}
          </button>
          <span className="spacer" />
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            {lang === 'hi' ? 'रद्द करें' : 'Cancel'}
          </button>
          <button type="submit" className="btn btn-primary" disabled={busy}>
            <Save size={14} /> {lang === 'hi' ? 'बदलाव सेव करें' : 'Save Changes'}
          </button>
        </div>
      </form>
    </div>
  );
};
