import React, { useMemo, useState } from 'react';
import { FileSpreadsheet, Download, FileDown } from 'lucide-react';
import { api, isTauri, pickOpenFile, pickSaveFile } from '../lib/api';
import type { CutPlanResult, Order } from '../lib/types';
import { GreenBarChart } from '../components/MiniCharts';
import type { Lang } from '../i18n/strings';

interface Props {
  lang: Lang;
  orders: Order[];
  cutPlan: CutPlanResult;
  onNotify: (msg: string) => void;
  onDataChanged: () => Promise<void>;
}

export const AnalyticsScreen: React.FC<Props> = ({ lang, orders, cutPlan, onNotify, onDataChanged }) => {
  const [busy, setBusy] = useState(false);

  const stageBars = useMemo(() => {
    const m = new Map<string, number>();
    for (const o of orders) m.set(o.stage, (m.get(o.stage) ?? 0) + o.sqft);
    return [...m.entries()]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 8)
      .map(([label, value]) => ({ label, value: Math.round(value * 100) / 100 }));
  }, [orders]);

  const partyBars = useMemo(() => {
    const m = new Map<string, number>();
    for (const o of orders) m.set(o.customer_name, (m.get(o.customer_name) ?? 0) + o.sqft);
    return [...m.entries()]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 8)
      .map(([label, value]) => ({ label, value: Math.round(value * 100) / 100 }));
  }, [orders]);

  const runSaveExport = async (
    defaultName: string,
    filterName: string,
    ext: string,
    fn: (dest: string) => Promise<void>
  ) => {
    if (!isTauri()) {
      onNotify(`Open GlassPulse.exe to save ${defaultName}`);
      return;
    }
    try {
      const dest = await pickSaveFile(defaultName, [{ name: filterName, extensions: [ext] }]);
      if (!dest) return;
      setBusy(true);
      await fn(dest);
      onNotify(`Saved: ${dest}`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleImportExcel = async () => {
    if (!isTauri()) {
      onNotify('Open GlassPulse.exe to import Working Excel files.');
      return;
    }
    try {
      const path = await pickOpenFile([{ name: 'Excel Workbooks', extensions: ['xlsx', 'xlsm', 'xls'] }]);
      if (!path) return;
      setBusy(true);
      const res = await api.importExcelIntoDb(path);
      await onDataChanged();
      onNotify(
        `Imported ${res.file_name}: +${res.orders_added} orders, ${res.orders_skipped_dup} dup skipped, ${res.stock_upserted} stock synced`
      );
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
          <h1 className="page-title">{lang === 'hi' ? 'एनालिटिक्स व एक्सपोर्ट हब' : 'Analytics & Export Hub'}</h1>
          <p className="page-subtitle">
            {lang === 'hi'
              ? 'नॉन-लॉकिंग Excel इम्पोर्ट, चार्ट सहित XLSX/CSV एक्सपोर्ट और A4 कट प्लान PDF'
              : 'Non-locking Excel import, chart-enabled XLSX/CSV exports, and A4 cut plan PDF'}
          </p>
        </div>
        <button type="button" className="btn btn-primary" disabled={busy} onClick={handleImportExcel}>
          <FileSpreadsheet size={15} /> {lang === 'hi' ? 'Working Excel इम्पोर्ट' : 'Import Working Excel'}
        </button>
      </div>

      <section className="card mb-16">
        <div className="row-flex">
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              runSaveExport('GlassPulse_Active_Orders.xlsx', 'Excel Workbook', 'xlsx', (d) =>
                api.exportOrdersXlsx(d, false)
              )
            }
          >
            <Download size={14} /> Active Orders (.xlsx)
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              runSaveExport('GlassPulse_All_Orders.xlsx', 'Excel Workbook', 'xlsx', (d) =>
                api.exportOrdersXlsx(d, true)
              )
            }
          >
            <Download size={14} /> All Orders (.xlsx)
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              runSaveExport('GlassPulse_All_Orders.csv', 'CSV File', 'csv', (d) =>
                api.exportOrdersCsv(d, true)
              )
            }
          >
            <Download size={14} /> All Orders (.csv)
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              runSaveExport('GlassPulse_Inventory.xlsx', 'Excel Workbook', 'xlsx', (d) =>
                api.exportInventoryXlsx(d)
              )
            }
          >
            <Download size={14} /> Inventory (.xlsx)
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              runSaveExport(`${cutPlan.plan_code}.pdf`, 'PDF Document', 'pdf', (d) =>
                api.exportCutPlanPdf(cutPlan, d)
              )
            }
          >
            <FileDown size={14} /> Current 2D Cut Plan (.pdf)
          </button>
        </div>
      </section>

      <div className="grid-2">
        <section className="card">
          <div className="row-flex mb-12">
            <strong>{lang === 'hi' ? 'स्टेज अनुसार वॉल्यूम (Sq.Ft)' : 'Volume by Production Stage (Sq.Ft)'}</strong>
          </div>
          {stageBars.length === 0 ? (
            <div className="small muted">No orders yet.</div>
          ) : (
            <GreenBarChart data={stageBars} unit="sf" />
          )}
        </section>

        <section className="card">
          <div className="row-flex mb-12">
            <strong>{lang === 'hi' ? 'शीर्ष पार्टियाँ (Sq.Ft)' : 'Top Parties (Sq.Ft)'}</strong>
          </div>
          {partyBars.length === 0 ? (
            <div className="small muted">No orders yet.</div>
          ) : (
            <GreenBarChart data={partyBars} unit="sf" />
          )}
        </section>
      </div>
    </>
  );
};
