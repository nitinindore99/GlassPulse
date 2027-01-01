import React, { useEffect, useMemo, useState } from 'react';
import { Truck, FileDown, CheckSquare, Square, RefreshCw } from 'lucide-react';
import { api, isTauri, pickSaveFile } from '../lib/api';
import type { AppConfig, Order, WorkOrder } from '../lib/types';
import type { Lang } from '../i18n/strings';

interface Props {
  lang: Lang;
  orders: Order[];
  cfg: AppConfig | null;
  onNotify: (msg: string) => void;
  onDataChanged: () => Promise<void>;
}

const CLOSED_KEYS = ['DELIVERED', 'DISPATCHED', 'SENT TO PLANT', 'ORDER REJECTED'];

export const WorkOrderScreen: React.FC<Props> = ({ lang, orders, cfg, onNotify, onDataChanged }) => {
  const [docNo, setDocNo] = useState('114');
  const [vehicle, setVehicle] = useState(cfg?.default_vehicle || 'MP09DQ2277');
  const [driver, setDriver] = useState(cfg?.default_driver || 'LAKHAN');
  const [stageFilter, setStageFilter] = useState<'OPEN' | 'READY' | 'PROCESSING' | 'PENDING'>('OPEN');
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [markDispatched, setMarkDispatched] = useState(true);
  const [history, setHistory] = useState<WorkOrder[]>([]);
  const [busy, setBusy] = useState(false);

  const loadMeta = async () => {
    if (!isTauri()) return;
    try {
      const [nextNo, hist] = await Promise.all([api.nextWoDocNo(), api.listWorkOrders(50)]);
      setDocNo(nextNo);
      setHistory(hist);
    } catch (e) {
      onNotify(String(e));
    }
  };

  useEffect(() => {
    loadMeta();
  }, []);

  const visibleOrders = useMemo(() => {
    return orders.filter((o) => {
      const st = o.stage.toUpperCase();
      if (stageFilter === 'READY') return st.startsWith('READY');
      if (stageFilter === 'PENDING') return st === 'PENDING AT CUTTING';
      if (stageFilter === 'PROCESSING') {
        return !st.startsWith('READY') && st !== 'PENDING AT CUTTING' && !CLOSED_KEYS.includes(st);
      }
      return !CLOSED_KEYS.includes(st);
    });
  }, [orders, stageFilter]);

  const selectedOrders = orders.filter((o) => selectedIds.includes(o.id));
  const goingPcs = selectedOrders.reduce((s, o) => s + o.qty, 0);
  const goingSqft = selectedOrders.reduce((s, o) => s + o.sqft, 0);

  const handleGenerateWo = async () => {
    if (selectedIds.length === 0) {
      onNotify('Select at least one order for this Work Order.');
      return;
    }
    if (!isTauri()) {
      onNotify(`Work Order #${docNo} ready (open GlassPulse.exe to save PDF)`);
      return;
    }
    try {
      const dest = await pickSaveFile(`Modern_WO_${docNo}.pdf`, [
        { name: 'PDF Document', extensions: ['pdf'] },
      ]);
      if (!dest) return;
      setBusy(true);
      await api.createDispatchWorkOrder({
        orderIds: selectedIds,
        vehicle,
        driver,
        docNo,
        destPdfPath: dest,
        markDispatched,
      });
      setSelectedIds([]);
      await onDataChanged();
      await loadMeta();
      onNotify(`Work Order #${docNo} PDF saved: ${dest}`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const vehicles = cfg?.vehicles_list?.length ? cfg.vehicles_list : ['MP09DQ2277', 'MP09-VEH-2', 'MP09-VEH-3'];
  const drivers = cfg?.drivers_list?.length ? cfg.drivers_list : ['LAKHAN', 'DAYS SINGH', 'SURENDRA', 'RANJIT', 'SACHIN'];

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">{lang === 'hi' ? 'मॉडर्न W O बिल्डर' : 'Modern W O Builder'}</h1>
          <p className="page-subtitle">
            {lang === 'hi'
              ? 'डिस्पैच वर्क ऑर्डर सीरियल #114+, गाड़ी/ड्राइवर चयन और प्रिंट-रेडी A4 PDF'
              : 'Dispatch Work Order serial #114+, vehicle/driver assignment, and printable A4 PDF'}
          </p>
        </div>
        <button type="button" className="btn btn-primary" disabled={busy} onClick={handleGenerateWo}>
          <FileDown size={15} /> {lang === 'hi' ? `W O #${docNo} PDF बनाएं` : `Generate W O #${docNo} PDF`}
        </button>
      </div>

      <section className="card mb-16">
        <div className="form-grid">
          <div className="field">
            <label>W O Serial #</label>
            <input className="input tabular" value={docNo} onChange={(e) => setDocNo(e.target.value)} />
          </div>
          <div className="field">
            <label>Vehicle</label>
            <select className="select" value={vehicle} onChange={(e) => setVehicle(e.target.value)}>
              {vehicles.map((v) => <option key={v} value={v}>{v}</option>)}
            </select>
          </div>
          <div className="field">
            <label>Driver</label>
            <select className="select" value={driver} onChange={(e) => setDriver(e.target.value)}>
              {drivers.map((d) => <option key={d} value={d}>{d}</option>)}
            </select>
          </div>
          <div className="field" style={{ justifyContent: 'flex-end' }}>
            <label className="row-flex small" style={{ height: 36, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={markDispatched}
                onChange={(e) => setMarkDispatched(e.target.checked)}
              />
              <span>Mark selected as DISPATCHED</span>
            </label>
          </div>
        </div>
      </section>

      <div className="row-flex mb-12">
        <div className="tabs" style={{ marginBottom: 0, borderBottom: 'none' }}>
          {(['OPEN', 'READY', 'PROCESSING', 'PENDING'] as const).map((f) => (
            <button
              key={f}
              type="button"
              className={`tab-btn ${stageFilter === f ? 'active' : ''}`}
              onClick={() => setStageFilter(f)}
            >
              {f}
            </button>
          ))}
        </div>
        <span className="spacer" />
        <span className="badge badge-green tabular">
          Selected: {selectedIds.length} orders · {goingPcs} pcs · {goingSqft.toFixed(1)} sf
        </span>
        <button type="button" className="btn btn-sm" onClick={() => setSelectedIds(visibleOrders.map((o) => o.id))}>
          <CheckSquare size={13} /> Select All
        </button>
        <button
          type="button"
          className="btn btn-sm"
          onClick={() => setSelectedIds(orders.filter((o) => o.stage.startsWith('READY')).map((o) => o.id))}
        >
          <Truck size={13} /> Auto-Pick Ready
        </button>
        <button type="button" className="btn btn-sm" onClick={() => setSelectedIds([])}>
          <Square size={13} /> Clear
        </button>
      </div>

      <div className="table-wrap mb-16">
        <table className="gp-table">
          <thead>
            <tr>
              <th style={{ width: 38 }}>Go</th>
              <th>Order #</th>
              <th>Party</th>
              <th>Glass</th>
              <th className="num">Qty</th>
              <th className="num">Sq.Ft</th>
              <th>Stage</th>
            </tr>
          </thead>
          <tbody>
            {visibleOrders.length === 0 ? (
              <tr><td colSpan={7} className="small muted">No open orders match this stage filter.</td></tr>
            ) : (
              visibleOrders.map((o) => (
                <tr key={o.id}>
                  <td>
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(o.id)}
                      onChange={(e) =>
                        setSelectedIds((prev) =>
                          e.target.checked ? [...prev, o.id] : prev.filter((id) => id !== o.id)
                        )
                      }
                      aria-label={`Include order ${o.order_no}`}
                    />
                  </td>
                  <td><strong>#{o.order_no}</strong></td>
                  <td>{o.customer_name}</td>
                  <td>{o.glass_name}</td>
                  <td className="num">{o.qty}</td>
                  <td className="num">{o.sqft.toFixed(2)}</td>
                  <td><span className="badge badge-green">{o.stage}</span></td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <section className="card">
        <div className="row-flex mb-12">
          <strong>{lang === 'hi' ? 'पिछले डिस्पैच वर्क ऑर्डर' : 'Saved Work Orders History'} ({history.length})</strong>
          <span className="spacer" />
          <button type="button" className="btn btn-sm" onClick={loadMeta}>
            <RefreshCw size={13} /> Refresh
          </button>
        </div>
        <div className="table-wrap">
          <table className="gp-table">
            <thead><tr><th>Doc #</th><th>Date</th><th>Vehicle</th><th>Driver</th><th className="num">Going Pcs</th><th>PDF</th></tr></thead>
            <tbody>
              {history.length === 0 ? (
                <tr><td colSpan={6} className="small muted">No Work Orders generated yet.</td></tr>
              ) : (
                history.map((w) => (
                  <tr key={w.id}>
                    <td><strong>#{w.doc_no}</strong></td>
                    <td className="tabular">{w.wo_date}</td>
                    <td>{w.vehicle}</td>
                    <td>{w.driver}</td>
                    <td className="num">{w.going_pcs}</td>
                    <td className="small muted">{w.pdf_path}</td>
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
