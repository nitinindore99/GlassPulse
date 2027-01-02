import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import {
  Pencil,
  Trash2,
  ChevronRight,
  ChevronDown,
  CopyPlus,
  Scissors,
  AlertTriangle,
  Copy,
  QrCode,
  ExternalLink,
  Layers,
  Flag,
  Sparkles,
  FolderSearch,
} from 'lucide-react';
import type { Order } from '../lib/types';
import type { Lang } from '../i18n/strings';
import type { StageOption } from './EditOrderModal';

interface Props {
  x: number;
  y: number;
  order: Order;
  selectedCount: number;
  isExpanded: boolean;
  stages: StageOption[];
  lang: Lang;
  onClose: () => void;
  onEdit: (order: Order) => void;
  onToggleSizes: (orderId: number) => void;
  onMoveStage: (orderIds: number[], stage: string) => void;
  onSetPriority: (order: Order, priority: string) => void;
  onSetPolish: (order: Order, polish: string) => void;
  onDuplicate: (order: Order) => void;
  onSendOptimizer: (order: Order) => void;
  onLogBreakage: (order: Order) => void;
  onWhatsappCopy: (order: Order) => void;
  onShowQr: (order: Order) => void;
  onOpenPdf: (order: Order) => void;
  onAutoFillSizes?: (order: Order) => void;
  onDelete: (order: Order) => void;
  onBulkDelete: () => void;
}

export const OrderContextMenu: React.FC<Props> = ({
  x,
  y,
  order,
  selectedCount,
  isExpanded,
  stages,
  lang,
  onClose,
  onEdit,
  onToggleSizes,
  onMoveStage,
  onSetPriority,
  onSetPolish,
  onDuplicate,
  onSendOptimizer,
  onLogBreakage,
  onWhatsappCopy,
  onShowQr,
  onOpenPdf,
  onAutoFillSizes,
  onDelete,
  onBulkDelete,
}) => {
  const [showStages, setShowStages] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: x, top: y });

  useLayoutEffect(() => {
    const el = menuRef.current;
    const w = el?.offsetWidth || 276;
    const h = el?.offsetHeight || 420;
    const left = Math.max(8, Math.min(x, window.innerWidth - w - 10));
    const top = Math.max(8, Math.min(y, window.innerHeight - h - 10));
    setPos({ left, top });
  }, [x, y, showStages, selectedCount]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    const onDown = () => onClose();
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mousedown', onDown);
    };
  }, [onClose]);

  const act = (fn: () => void) => {
    onClose();
    fn();
  };

  return (
    <div
      ref={menuRef}
      className="ctx-menu"
      style={{ left: pos.left, top: pos.top, width: 280 }}
      role="menu"
      aria-label={`Actions for order ${order.order_no}`}
      onMouseDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="ctx-hdr">
        <div className="row-flex" style={{ gap: 6 }}>
          <strong className="small tabular">#{order.order_no}</strong>
          <span className="badge badge-green" style={{ fontSize: 10 }}>{order.qty} pcs</span>
          <span className="small muted">{order.sqft.toFixed(1)} sf</span>
        </div>
        <div className="small muted" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {order.customer_name} · {order.glass_name}
        </div>
      </div>

      {/* Primary actions pinned right at the TOP — never clipped on smaller screens! */}
      <button type="button" className="ctx-item" role="menuitem" onClick={() => act(() => onEdit(order))}>
        <Pencil size={14} />
        <span><strong>{lang === 'hi' ? 'एडिट / मॉडिफाई ऑर्डर' : 'Edit / Modify Order'}</strong></span>
      </button>

      <button
        type="button"
        className="ctx-item danger"
        role="menuitem"
        style={{ background: 'var(--danger-bg)', fontWeight: 700, marginTop: 2 }}
        onClick={() => act(() => onDelete(order))}
      >
        <Trash2 size={14} />
        <span>{lang === 'hi' ? `ऑर्डर डिलीट करें (#${order.order_no})` : `Delete Order (#${order.order_no})`}</span>
      </button>

      {selectedCount > 1 && (
        <button
          type="button"
          className="ctx-item danger"
          role="menuitem"
          style={{ background: 'var(--danger-bg)', fontWeight: 700, marginTop: 2 }}
          onClick={() => act(onBulkDelete)}
        >
          <Trash2 size={14} />
          <span>
            {lang === 'hi'
              ? `चुने हुए सभी ${selectedCount} ऑर्डर डिलीट करें`
              : `Delete All ${selectedCount} Selected Orders`}
          </span>
        </button>
      )}

      <div className="ctx-sep" />

      <button
        type="button"
        className="ctx-item"
        role="menuitem"
        onClick={() => setShowStages((s) => !s)}
      >
        <Layers size={14} />
        <span>{lang === 'hi' ? 'स्टेज बदलें (सभी 14)' : 'Move to Stage (All 14)'}</span>
        <span className="spacer" />
        {showStages ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
      </button>

      {showStages && (
        <div
          style={{
            padding: '4px 6px',
            maxHeight: 168,
            overflowY: 'auto',
            borderLeft: '2px solid var(--accent-soft-strong)',
            marginLeft: 12,
          }}
        >
          {stages.map((st) => (
            <button
              key={st.key}
              type="button"
              className="ctx-item"
              style={{
                padding: '4px 8px',
                fontSize: 11.6,
                fontWeight: order.stage === st.key ? 700 : 500,
                color: order.stage === st.key ? 'var(--accent)' : undefined,
              }}
              onClick={() => act(() => onMoveStage([order.id], st.key))}
            >
              {lang === 'hi' ? st.labelHi : st.labelEn}
            </button>
          ))}
        </div>
      )}

      <div className="small muted" style={{ padding: '4px 10px 0', display: 'flex', alignItems: 'center', gap: 5, fontSize: 10.5 }}>
        <Flag size={10} /> {lang === 'hi' ? 'प्राथमिकता' : 'Priority'}
      </div>
      <div className="ctx-pills">
        {['NORMAL', 'URGENT', 'REMAKE'].map((pr) => (
          <button
            key={pr}
            type="button"
            className={`ctx-pill ${order.priority === pr ? 'active' : ''}`}
            onClick={() => act(() => onSetPriority(order, pr))}
          >
            {pr}
          </button>
        ))}
      </div>

      <div className="small muted" style={{ padding: '0 10px', display: 'flex', alignItems: 'center', gap: 5, fontSize: 10.5 }}>
        <Sparkles size={10} /> {lang === 'hi' ? 'क्विक पॉलिश' : 'Quick Polish'}
      </div>
      <div className="ctx-pills">
        {['RG', 'CEP', 'Half Round', 'Bevel'].map((pol) => (
          <button
            key={pol}
            type="button"
            className={`ctx-pill ${order.polish === pol ? 'active' : ''}`}
            onClick={() => act(() => onSetPolish(order, pol))}
          >
            {pol}
          </button>
        ))}
      </div>

      <div className="ctx-sep" />

      {/* Compact 2-column action grid so ENTIRE menu fits cleanly on 720p screens */}
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
        {order.pieces && order.pieces.length > 0 && (
          <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onToggleSizes(order.id))}>
            {isExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
            <span>{isExpanded ? 'Hide Sizes' : `Sizes (${order.pieces.length})`}</span>
          </button>
        )}
        <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onDuplicate(order))}>
          <CopyPlus size={13} />
          <span>{lang === 'hi' ? 'डुप्लीकेट' : 'Duplicate'}</span>
        </button>
        <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onSendOptimizer(order))}>
          <Scissors size={13} />
          <span>{lang === 'hi' ? '2D कट प्लान' : 'Optimizer'}</span>
        </button>
        <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onLogBreakage(order))}>
          <AlertTriangle size={13} />
          <span>{lang === 'hi' ? 'रीमेक' : 'Breakage'}</span>
        </button>
        <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onWhatsappCopy(order))}>
          <Copy size={13} />
          <span>WhatsApp</span>
        </button>
        <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8 }} onClick={() => act(() => onShowQr(order))}>
          <QrCode size={13} />
          <span>QR Sticker</span>
        </button>
        {onAutoFillSizes && (
          <button
            type="button"
            className="ctx-item"
            style={{ padding: '6px 8px', fontSize: 11.8, gridColumn: '1 / -1' }}
            onClick={() => act(() => onAutoFillSizes(order))}
          >
            <FolderSearch size={13} />
            <span>
              {lang === 'hi'
                ? 'PDF फ़ोल्डरों से साइज़ खोजें (Auto-Fill)'
                : 'Find Sizes from PDFs (Auto-Fill)'}
            </span>
          </button>
        )}
        {order.pdf_path && (
          <button type="button" className="ctx-item" style={{ padding: '6px 8px', fontSize: 11.8, gridColumn: '1 / -1' }} onClick={() => act(() => onOpenPdf(order))}>
            <ExternalLink size={13} />
            <span>{lang === 'hi' ? 'लिंक्ड PDF खोलें' : 'Open Linked PDF'}</span>
          </button>
        )}
      </div>
    </div>
  );
};
