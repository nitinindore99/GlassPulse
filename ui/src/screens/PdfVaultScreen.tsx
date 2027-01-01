import React, { useEffect, useState } from 'react';
import {
  FileUp,
  FileSpreadsheet,
  CheckSquare,
  Square,
  PlusCircle,
  RefreshCw,
  ChevronDown,
  ChevronRight,
} from 'lucide-react';
import { api, isTauri, pickOpenFile } from '../lib/api';
import type { ParsedDocument, ParsedGlassSection, PdfVaultItem } from '../lib/types';
import type { Lang } from '../i18n/strings';

interface Props {
  lang: Lang;
  onNotify: (msg: string) => void;
  onDataChanged: () => Promise<void>;
}

function mmToInch(mm: number): string {
  if (!mm || mm <= 0) return '-';
  return (mm / 25.4).toFixed(1);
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

const SectionSizesTable: React.FC<{ sec: ParsedGlassSection; lang: Lang }> = ({ sec, lang }) => {
  const totHoles = sec.pieces.reduce((a, p) => a + (p.holes || 0), 0);
  const totCo = sec.pieces.reduce((a, p) => a + (p.cutouts || 0), 0);
  return (
    <div className="sub-table-wrap">
      <table className="gp-subtable">
        <thead>
          <tr>
            <th style={{ width: 48 }}>Sr</th>
            <th className="num">Width (mm)</th>
            <th className="num">Height (mm)</th>
            <th className="num">Inch (W × H)</th>
            <th className="num" style={{ width: 64 }}>Qty</th>
            <th className="num">Sq.Ft</th>
            <th>{lang === 'hi' ? 'पॉलिश' : 'Polish'}</th>
            <th className="num" style={{ width: 58 }}>Hole</th>
            <th className="num" style={{ width: 58 }}>CO</th>
            <th>{lang === 'hi' ? 'रिमार्क' : 'Remark'}</th>
          </tr>
        </thead>
        <tbody>
          {sec.pieces.map((p, pi) => (
            <tr key={`${p.sr}-${pi}`}>
              <td className="tabular"><strong>{p.sr}</strong></td>
              <td className="num">{Math.round(p.width_mm)}</td>
              <td className="num">{Math.round(p.height_mm)}</td>
              <td className="num muted">
                {mmToInch(p.width_mm)} × {mmToInch(p.height_mm)}"
              </td>
              <td className="num"><strong>{p.qty}</strong></td>
              <td className="num">{(p.sqft || 0).toFixed(2)}</td>
              <td>{p.polish || sec.polish || '-'}</td>
              <td className="num">{p.holes || 0}</td>
              <td className="num">{p.cutouts || 0}</td>
              <td className="small">{p.remarks || '-'}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <td colSpan={4}>
              {lang === 'hi' ? 'सेक्शन टोटल' : 'Section Total'} ({sec.pieces.length} {lang === 'hi' ? 'साइज़' : 'sizes'})
            </td>
            <td className="num">{sec.total_qty} pcs</td>
            <td className="num">{sec.total_sqft.toFixed(2)}</td>
            <td>{sec.polish || '-'}</td>
            <td className="num">{totHoles}</td>
            <td className="num">{totCo}</td>
            <td></td>
          </tr>
        </tfoot>
      </table>
    </div>
  );
};

export const PdfVaultScreen: React.FC<Props> = ({ lang, onNotify, onDataChanged }) => {
  const [vault, setVault] = useState<PdfVaultItem[]>([]);
  const [search, setSearch] = useState('');
  const [parsed, setParsed] = useState<ParsedDocument | null>(null);
  const [parsedPath, setParsedPath] = useState('');
  const [selectedSecs, setSelectedSecs] = useState<Record<number, boolean>>({});
  const [expandedVaultId, setExpandedVaultId] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const loadVault = async (q = '') => {
    if (!isTauri()) return;
    try {
      setVault(await api.listPdfVault(q, 200));
    } catch (e) {
      onNotify(String(e));
    }
  };

  useEffect(() => {
    loadVault('');
  }, []);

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
      setParsed(doc);
      setParsedPath(path);
      const defaults: Record<number, boolean> = {};
      doc.sections.forEach((s, i) => {
        defaults[i] = s.cut_here_default;
      });
      setSelectedSecs(defaults);
      await api.savePdfToVault(path, doc, 'PDF Vault Import', false);
      await loadVault(search);
      if (doc.doc_type === 'BLOCKED_PI' || doc.doc_type === 'IMAGE_PDF') {
        onNotify(doc.blocked_reason || `Parsed type: ${doc.doc_type}`);
      } else {
        const totalSizes = doc.sections.reduce((a, s) => a + s.pieces.length, 0);
        onNotify(`Parsed ${doc.sections.length} glass types · ${totalSizes} sizes · ${doc.total_qty} pcs`);
      }
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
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
      await onDataChanged();
      onNotify(
        `Excel imported (${res.file_name}): +${res.orders_added} orders, ${res.orders_skipped_dup} skipped, ${res.stock_upserted} stock rows`
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleAddSelectedToCutting = async () => {
    if (!parsed) return;
    const chosen = parsed.sections.filter((_, idx) => selectedSecs[idx]);
    if (chosen.length === 0) {
      onNotify(lang === 'hi' ? 'कम से कम एक ग्लास सेक्शन चुनें।' : 'Select at least one glass section first.');
      return;
    }
    setBusy(true);
    try {
      let added = 0;
      for (const sec of chosen) {
        await api.addOrder({
          order_no: parsed.order_no || `PDF-${Date.now().toString().slice(-5)}`,
          pi_no: '',
          customer_name: parsed.customer_name || 'Walk-in / PDF Order',
          glass_name: sec.normalized_label && sec.normalized_label !== sec.glass_name
            ? `${sec.normalized_label} (${sec.glass_name})`
            : sec.glass_name,
          thickness_mm: sec.thickness_mm,
          qty: sec.total_qty,
          sqft: sec.total_sqft,
          stage: 'PENDING AT CUTTING',
          priority: 'NORMAL',
          polish: sec.polish || 'RG',
          source: 'PDF Vault',
          order_date: parsed.order_date || new Date().toISOString().slice(0, 10),
          farma_alert: sec.farma_alert,
          remarks: sec.cut_here_reason,
          pdf_path: parsedPath,
          is_recut: false,
          parent_order_no: '',
          pieces: sec.pieces.map((p) => ({
            sr: p.sr,
            height_mm: p.height_mm,
            width_mm: p.width_mm,
            qty: p.qty,
            sqft: p.sqft,
            piece_type: 'BL',
            special: '',
            polish: p.polish || sec.polish || 'RG',
            bevel_mm: 0,
            holes: p.holes,
            cutouts: p.cutouts,
            frosting: false,
            toughening: false,
            remarks: p.remarks,
            needs_details: false,
          })),
        });
        added += 1;
      }
      if (parsedPath) {
        await api.savePdfToVault(parsedPath, parsed, 'PDF Vault Import', true);
      }
      await onDataChanged();
      await loadVault(search);
      onNotify(
        lang === 'hi'
          ? `${added} ग्लास सेक्शन कटिंग पेंडिंग में जोड़ दिए गए!`
          : `Added ${added} glass section(s) to Pending at Cutting!`
      );
      setParsed(null);
      setParsedPath('');
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const parsedTotalSizes = parsed ? parsed.sections.reduce((a, s) => a + s.pieces.length, 0) : 0;
  const parsedTotalHoles = parsed
    ? parsed.sections.reduce((a, s) => a + s.pieces.reduce((h, p) => h + (p.holes || 0), 0), 0)
    : 0;
  const parsedTotalCo = parsed
    ? parsed.sections.reduce((a, s) => a + s.pieces.reduce((c, p) => c + (p.cutouts || 0), 0), 0)
    : 0;

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">{lang === 'hi' ? 'PDF वॉल्ट व स्कैन' : 'PDF Vault & Scan'}</h1>
          <p className="page-subtitle">
            {lang === 'hi'
              ? 'हर ग्लास नाम, कुल साइज़ रो, MM/Inch माप, Holes, CO और Stock Match की पूरी लाइन्ड टेबल'
              : 'Full lined breakdown of glass names, size rows, MM/Inch dimensions, holes, CO & stock match'}
          </p>
        </div>
        <div className="row-flex">
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => handleOpenPdf(false)}>
            <FileUp size={15} /> {lang === 'hi' ? 'PDF चुनें और पढ़ें' : 'Open PDF Job Card'}
          </button>
          <button type="button" className="btn" disabled={busy} onClick={handleImportExcel}>
            <FileSpreadsheet size={15} /> {lang === 'hi' ? 'Excel इम्पोर्ट करें' : 'Import Excel'}
          </button>
        </div>
      </div>

      {parsed && (
        <section className="card mb-16">
          <div className="row-flex mb-12">
            <div>
              <div className="row-flex" style={{ gap: 8 }}>
                <strong style={{ fontSize: 16 }}>
                  {parsed.order_no ? `#${parsed.order_no}` : 'Parsed PDF'} — {parsed.customer_name || 'Unknown Party'}
                </strong>
                {parsed.firm && <span className="badge badge-green">{parsed.firm}</span>}
                {parsed.order_date && <span className="badge">{parsed.order_date}</span>}
              </div>
              <div className="small muted">
                Format: {parsed.doc_type}
                {parsed.blocked_reason ? ` · ${parsed.blocked_reason}` : ''}
              </div>
            </div>
            <span className="spacer" />
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => {
                const next: Record<number, boolean> = {};
                parsed.sections.forEach((_, i) => (next[i] = true));
                setSelectedSecs(next);
              }}
            >
              <CheckSquare size={13} /> Select All
            </button>
            <button type="button" className="btn btn-sm" onClick={() => setSelectedSecs({})}>
              <Square size={13} /> Clear
            </button>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => {
                const next: Record<number, boolean> = {};
                parsed.sections.forEach((s, i) => (next[i] = s.cut_here_default));
                setSelectedSecs(next);
              }}
            >
              Defaults
            </button>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={busy}
              onClick={handleAddSelectedToCutting}
            >
              <PlusCircle size={13} /> {lang === 'hi' ? 'चुने हुए कटिंग में भेजें' : 'Add Selected to Cutting'}
            </button>
          </div>

          <div className="summary-strip">
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'ग्लास टाइप' : 'Glass Types'}</div>
              <div className="val">{parsed.sections.length}</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'कुल साइज़ रो' : 'Total Sizes'}</div>
              <div className="val">{parsedTotalSizes}</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'कुल पीस (Qty)' : 'Total Pieces'}</div>
              <div className="val accent">{parsed.total_qty} pcs</div>
            </div>
            <div className="summary-cell">
              <div className="label">{lang === 'hi' ? 'कुल क्षेत्रफल' : 'Total Area'}</div>
              <div className="val">{parsed.total_sqft.toFixed(2)} sf</div>
            </div>
            <div className="summary-cell">
              <div className="label">Holes / Cutouts</div>
              <div className="val">{parsedTotalHoles}H / {parsedTotalCo}CO</div>
            </div>
          </div>

          {parsed.sections.length === 0 ? (
            <div className="small muted">
              No glass cutting sections detected in this PDF ({parsed.blocked_reason || 'try manual check'}).
            </div>
          ) : (
            parsed.sections.map((sec, i) => {
              const secHoles = sec.pieces.reduce((a, p) => a + (p.holes || 0), 0);
              const secCo = sec.pieces.reduce((a, p) => a + (p.cutouts || 0), 0);
              return (
                <div className="section-block" key={`${sec.glass_name}-${i}`}>
                  <div className="section-block-hdr">
                    <input
                      type="checkbox"
                      checked={!!selectedSecs[i]}
                      onChange={(e) =>
                        setSelectedSecs((prev) => ({ ...prev, [i]: e.target.checked }))
                      }
                      aria-label={`Select section ${sec.glass_name}`}
                      style={{ width: 16, height: 16 }}
                    />
                    <div style={{ minWidth: 220 }}>
                      <strong style={{ fontSize: 14 }}>
                        {i + 1}. {sec.normalized_label || sec.glass_name}
                      </strong>
                      {sec.glass_name !== sec.normalized_label && (
                        <div className="small muted">{sec.glass_name}</div>
                      )}
                    </div>
                    <span className="badge">{sec.thickness_mm}mm</span>
                    <span className="badge">{sec.pieces.length} {lang === 'hi' ? 'साइज़' : 'sizes'}</span>
                    <span className="badge badge-green">{sec.total_qty} pcs</span>
                    <span className="badge">{sec.total_sqft.toFixed(2)} sq.ft</span>
                    {(secHoles > 0 || secCo > 0) && (
                      <span className="badge">{secHoles}H · {secCo}CO</span>
                    )}
                    <span className="spacer" />
                    {sec.farma_alert && <span className="badge badge-danger">{sec.farma_alert}</span>}
                    <span className={`badge ${sec.stock_matched_qty > 0 ? 'badge-green' : 'badge-warn'}`}>
                      {sec.stock_matched_qty > 0 ? `Stock: ${sec.stock_matched_qty} Sheets` : 'No Exact Stock Match'}
                    </span>
                  </div>
                  <div style={{ padding: 10 }}>
                    {sec.cut_here_reason && (
                      <div className="small muted mb-12" style={{ paddingLeft: 2 }}>
                        {lang === 'hi' ? 'रूल:' : 'Rule:'} {sec.cut_here_reason}
                      </div>
                    )}
                    <SectionSizesTable sec={sec} lang={lang} />
                  </div>
                </div>
              );
            })
          )}
        </section>
      )}

      <section className="card">
        <div className="row-flex mb-12">
          <strong>{lang === 'hi' ? 'सेव किए गए PDF रिकॉर्ड्स' : 'Saved PDF Vault'} ({vault.length})</strong>
          <span className="spacer" />
          <input
            className="input"
            style={{ width: 220, height: 32 }}
            placeholder="Filter vault..."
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
                <th>{lang === 'hi' ? 'ग्लास नाम व प्रकार' : 'Glass Names'}</th>
                <th className="num">{lang === 'hi' ? 'साइज़' : 'Sizes'}</th>
                <th className="num">{lang === 'hi' ? 'पीस (Qty)' : 'Pcs'}</th>
                <th className="num">Sq.Ft</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              {vault.length === 0 ? (
                <tr>
                  <td colSpan={9} className="small muted">
                    No PDFs imported yet. Click "Open PDF Job Card" above to parse and save.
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
                            aria-label={`Toggle details for order ${v.order_no}`}
                            title={lang === 'hi' ? 'ग्लास व साइज़ देखें' : 'Show glass & sizes'}
                          >
                            {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                          </button>
                        </td>
                        <td className="tabular">
                          <strong>#{v.order_no || '-'}</strong>
                          <div className="small muted">{v.order_date || '-'}</div>
                        </td>
                        <td>
                          {v.firm ? <span className="badge">{v.firm}</span> : <span className="muted">-</span>}
                        </td>
                        <td>
                          <strong>{v.customer_name || v.file_name}</strong>
                          <div className="small muted">{v.file_name}</div>
                        </td>
                        <td className="small">{v.glass_summary || '-'}</td>
                        <td className="num">{v.pieces_count}</td>
                        <td className="num"><strong>{v.total_qty}</strong></td>
                        <td className="num">{v.total_sqft.toFixed(2)}</td>
                        <td>
                          <span className={`badge ${v.added_to_cutting ? 'badge-green' : ''}`}>
                            {v.added_to_cutting ? 'In Cutting' : v.doc_type}
                          </span>
                        </td>
                      </tr>
                      {isOpen && (
                        <tr>
                          <td colSpan={9} style={{ padding: 12, background: 'var(--surface-subtle)' }}>
                            {secs.length === 0 ? (
                              <div className="small muted">No detailed size rows stored for this PDF.</div>
                            ) : (
                              secs.map((sec, si) => (
                                <div className="section-block" key={`${v.id}-${si}`}>
                                  <div className="section-block-hdr">
                                    <strong>{si + 1}. {sec.normalized_label || sec.glass_name}</strong>
                                    {sec.glass_name !== sec.normalized_label && (
                                      <span className="small muted">{sec.glass_name}</span>
                                    )}
                                    <span className="badge">{sec.pieces.length} sizes</span>
                                    <span className="badge badge-green">{sec.total_qty} pcs</span>
                                    <span className="badge">{sec.total_sqft.toFixed(2)} sq.ft</span>
                                  </div>
                                  <div style={{ padding: 8 }}>
                                    <SectionSizesTable sec={sec} lang={lang} />
                                  </div>
                                </div>
                              ))
                            )}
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
