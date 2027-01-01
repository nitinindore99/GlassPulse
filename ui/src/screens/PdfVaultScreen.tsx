import React, { useEffect, useState } from 'react';
import { FileUp, FileSpreadsheet, CheckSquare, Square, PlusCircle, RefreshCw } from 'lucide-react';
import { api, isTauri, pickOpenFile } from '../lib/api';
import type { ParsedDocument, PdfVaultItem } from '../lib/types';
import type { Lang } from '../i18n/strings';

interface Props {
  lang: Lang;
  onNotify: (msg: string) => void;
  onDataChanged: () => Promise<void>;
}

export const PdfVaultScreen: React.FC<Props> = ({ lang, onNotify, onDataChanged }) => {
  const [vault, setVault] = useState<PdfVaultItem[]>([]);
  const [search, setSearch] = useState('');
  const [parsed, setParsed] = useState<ParsedDocument | null>(null);
  const [parsedPath, setParsedPath] = useState('');
  const [selectedSecs, setSelectedSecs] = useState<Record<number, boolean>>({});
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

  const handleOpenPdf = async (manualMode = true) => {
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
        onNotify(`Parsed ${doc.sections.length} glass section(s) · ${doc.total_qty} pcs`);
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
      onNotify('Select at least one glass section first.');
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
          glass_name: sec.normalized_label || sec.glass_name,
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
      onNotify(`Added ${added} glass section(s) to Pending at Cutting!`);
      setParsed(null);
      setParsedPath('');
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">{lang === 'hi' ? 'PDF वॉल्ट व स्कैन' : 'PDF Vault & Scan'}</h1>
          <p className="page-subtitle">
            {lang === 'hi'
              ? 'मल्टी-हेडिंग Job Card PDF इम्पोर्ट, सख्त स्टॉक जाँच और नॉन-लॉकिंग Excel इम्पोर्ट'
              : 'Multi-heading Job Card PDF parser, strict stock check, and non-locking Excel import'}
          </p>
        </div>
        <div className="row-flex">
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => handleOpenPdf(true)}>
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
              <strong>
                {parsed.order_no ? `#${parsed.order_no}` : 'Parsed PDF'} — {parsed.customer_name || 'Unknown Party'}
              </strong>
              <div className="small muted">
                Type: {parsed.doc_type} · {parsed.total_qty} pcs · {parsed.total_sqft.toFixed(2)} sq.ft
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
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => setSelectedSecs({})}
            >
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
              <PlusCircle size={13} /> Add Selected to Cutting
            </button>
          </div>

          {parsed.sections.length === 0 ? (
            <div className="small muted">
              No glass cutting sections detected in this PDF ({parsed.blocked_reason || 'try manual check'}).
            </div>
          ) : (
            <div className="table-wrap">
              <table className="gp-table">
                <thead>
                  <tr>
                    <th style={{ width: 38 }}>Cut</th>
                    <th>Glass Heading</th>
                    <th className="num">Qty</th>
                    <th className="num">Sq.Ft</th>
                    <th>Stock Match</th>
                    <th>Rule / Alert</th>
                  </tr>
                </thead>
                <tbody>
                  {parsed.sections.map((sec, i) => {
                    const totHoles = sec.pieces.reduce((a, p) => a + (p.holes || 0), 0);
                    const totCo = sec.pieces.reduce((a, p) => a + (p.cutouts || 0), 0);
                    return (
                      <React.Fragment key={`${sec.glass_name}-${i}`}>
                        <tr>
                          <td>
                            <input
                              type="checkbox"
                              checked={!!selectedSecs[i]}
                              onChange={(e) =>
                                setSelectedSecs((prev) => ({ ...prev, [i]: e.target.checked }))
                              }
                              aria-label={`Select section ${sec.glass_name}`}
                            />
                          </td>
                          <td>
                            <strong>{sec.normalized_label || sec.glass_name}</strong>
                            <div className="small muted">
                              {sec.glass_name} · {sec.pieces.length} rows · {sec.polish}
                              {totHoles > 0 ? ` · ${totHoles} holes` : ''}
                              {totCo > 0 ? ` · ${totCo} CO` : ''}
                            </div>
                          </td>
                          <td className="num">{sec.total_qty}</td>
                          <td className="num">{sec.total_sqft.toFixed(2)}</td>
                          <td>
                            <span className={`badge ${sec.stock_matched_qty > 0 ? 'badge-green' : 'badge-warn'}`}>
                              {sec.stock_matched_qty > 0 ? `${sec.stock_matched_qty} Sheets` : 'No Exact Match'}
                            </span>
                          </td>
                          <td className="small">
                            {sec.farma_alert && <span className="badge badge-danger" style={{ marginRight: 6 }}>{sec.farma_alert}</span>}
                            <span className="muted">{sec.cut_here_reason}</span>
                          </td>
                        </tr>
                        {sec.pieces.length > 0 && (
                          <tr>
                            <td colSpan={6} style={{ padding: '6px 14px 10px 44px', background: 'var(--surface-subtle)' }}>
                              <div className="row-flex" style={{ flexWrap: 'wrap', gap: 6 }}>
                                {sec.pieces.map((p, pi) => (
                                  <span key={`${p.sr}-${pi}`} className="badge tabular" style={{ fontWeight: 500 }}>
                                    #{p.sr}: {Math.round(p.width_mm)}×{Math.round(p.height_mm)}mm ×{p.qty}
                                    {p.holes > 0 ? ` · ${p.holes}H` : ''}
                                    {p.cutouts > 0 ? ` · ${p.cutouts}CO` : ''}
                                    {p.remarks ? ` (${p.remarks})` : ''}
                                  </span>
                                ))}
                              </div>
                            </td>
                          </tr>
                        )}
                      </React.Fragment>
                    );
                  })}
                </tbody>
              </table>
            </div>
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
                <th>Order #</th>
                <th>Party</th>
                <th>Glass Summary</th>
                <th className="num">Qty</th>
                <th className="num">Sq.Ft</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              {vault.length === 0 ? (
                <tr>
                  <td colSpan={6} className="small muted">
                    No PDFs imported yet. Click "Open PDF Job Card" above to parse and save.
                  </td>
                </tr>
              ) : (
                vault.map((v) => (
                  <tr key={v.id}>
                    <td><strong>{v.order_no || '-'}</strong></td>
                    <td>{v.customer_name || v.file_name}</td>
                    <td className="small">{v.glass_summary || v.file_name}</td>
                    <td className="num">{v.total_qty}</td>
                    <td className="num">{v.total_sqft.toFixed(2)}</td>
                    <td>
                      <span className={`badge ${v.added_to_cutting ? 'badge-green' : ''}`}>
                        {v.added_to_cutting ? 'In Cutting' : v.doc_type}
                      </span>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
};
