import React, { useState } from 'react';
import type { SheetLayout } from '../lib/types';

interface Props {
  sheet: SheetLayout;
  monochrome?: boolean;
}

export const CuttingMapSvg: React.FC<Props> = ({ sheet, monochrome = false }) => {
  const [hoverInfo, setHoverInfo] = useState<string | null>(null);
  const pad = 42;
  const maxW = 780;
  const maxH = 440;
  const scale = Math.min(maxW / Math.max(sheet.sheet_width_mm, 1), maxH / Math.max(sheet.sheet_height_mm, 1));
  const sw = sheet.sheet_width_mm * scale;
  const sh = sheet.sheet_height_mm * scale;
  const vbW = sw + pad * 2;
  const vbH = sh + pad * 2;

  const pieceFill = monochrome ? '#FFFFFF' : 'var(--surface)';
  const pieceStroke = monochrome ? '#000000' : 'var(--accent)';
  const offcutFill = monochrome ? '#F2F2F2' : 'var(--accent-soft)';
  const offcutStroke = monochrome ? '#444444' : 'var(--accent)';
  const ink = monochrome ? '#000000' : 'var(--text)';
  const muted = monochrome ? '#444444' : 'var(--text-muted)';

  return (
    <div>
      <div
        style={{
          overflowX: 'auto',
          borderRadius: 12,
          border: `1px solid ${monochrome ? '#000' : 'var(--border)'}`,
          background: monochrome ? '#FFFFFF' : 'var(--surface-subtle)',
          padding: 12,
        }}
      >
        <svg
          viewBox={`0 0 ${vbW} ${vbH}`}
          style={{ width: '100%', maxHeight: 480, display: 'block' }}
          role="img"
          aria-label={`Cutting layout for sheet ${sheet.sheet_index}`}
        >
          {/* Rulers */}
          <text x={pad + sw / 2} y={20} textAnchor="middle" fill={muted} fontSize="12" fontWeight="600">
            {sheet.sheet_width_mm} mm ({sheet.source_code} · {sheet.rack_code})
          </text>
          <text
            x={16}
            y={pad + sh / 2}
            textAnchor="middle"
            fill={muted}
            fontSize="12"
            fontWeight="600"
            transform={`rotate(-90 16 ${pad + sh / 2})`}
          >
            {sheet.sheet_height_mm} mm
          </text>

          {/* Outer Glass Sheet */}
          <rect
            x={pad}
            y={pad}
            width={sw}
            height={sh}
            fill={monochrome ? '#FAFAFA' : 'var(--surface)'}
            stroke={ink}
            strokeWidth={1.6}
            rx={3}
          />

          {/* Edge Trim Margin */}
          {sheet.trim_mm > 0 && (
            <rect
              x={pad + sheet.trim_mm * scale}
              y={pad + sheet.trim_mm * scale}
              width={(sheet.sheet_width_mm - 2 * sheet.trim_mm) * scale}
              height={(sheet.sheet_height_mm - 2 * sheet.trim_mm) * scale}
              fill="none"
              stroke={muted}
              strokeDasharray="4 4"
              strokeWidth={0.9}
              opacity={0.55}
            />
          )}

          {/* Defect Zones */}
          {sheet.defect_zones.map((d, i) => (
            <g key={`def-${i}`}>
              <rect
                x={pad + d.x_mm * scale}
                y={pad + d.y_mm * scale}
                width={d.width_mm * scale}
                height={d.height_mm * scale}
                fill={monochrome ? '#DDD' : 'var(--danger-bg)'}
                stroke={monochrome ? '#000' : 'var(--danger-ink)'}
                strokeDasharray="3 3"
                strokeWidth={1.1}
              />
              <text
                x={pad + (d.x_mm + d.width_mm / 2) * scale}
                y={pad + (d.y_mm + d.height_mm / 2) * scale + 3}
                textAnchor="middle"
                fill={monochrome ? '#000' : 'var(--danger-ink)'}
                fontSize="10"
                fontWeight="600"
              >
                {d.label || 'DEFECT'}
              </text>
            </g>
          ))}

          {/* Usable Offcuts / Remnants */}
          {sheet.offcuts.map((oc, i) => (
            <g key={`oc-${i}`}>
              <rect
                x={pad + oc.x_mm * scale}
                y={pad + oc.y_mm * scale}
                width={oc.width_mm * scale}
                height={oc.height_mm * scale}
                fill={offcutFill}
                stroke={offcutStroke}
                strokeDasharray="5 4"
                strokeWidth={1.2}
                rx={2}
              />
              <text
                x={pad + (oc.x_mm + oc.width_mm / 2) * scale}
                y={pad + (oc.y_mm + oc.height_mm / 2) * scale - 4}
                textAnchor="middle"
                fill={offcutStroke}
                fontSize="10.5"
                fontWeight="700"
              >
                REMNANT
              </text>
              <text
                x={pad + (oc.x_mm + oc.width_mm / 2) * scale}
                y={pad + (oc.y_mm + oc.height_mm / 2) * scale + 10}
                textAnchor="middle"
                fill={muted}
                fontSize="9.5"
              >
                {oc.label} ({oc.sqft} sf)
              </text>
            </g>
          ))}

          {/* Placed Glass Pieces */}
          {sheet.placed.map((p) => {
            const x = pad + p.x_mm * scale;
            const y = pad + p.y_mm * scale;
            const w = p.width_mm * scale;
            const h = p.height_mm * scale;
            return (
              <g
                key={p.piece_id}
                style={{ cursor: 'pointer' }}
                onMouseEnter={() =>
                  setHoverInfo(
                    `#${p.order_no} Sr ${p.sr} (${p.customer_name}) — ${p.width_mm}×${p.height_mm} mm${p.rotated ? ' [Rotated]' : ''} · ${p.polish}${p.has_bevel ? ' · Bevel' : ''}${p.holes ? ` · ${p.holes} Holes` : ''}`
                  )
                }
                onMouseLeave={() => setHoverInfo(null)}
              >
                <rect
                  x={x}
                  y={y}
                  width={w}
                  height={h}
                  fill={pieceFill}
                  stroke={pieceStroke}
                  strokeWidth={1.5}
                  rx={2}
                />
                {w > 54 && h > 34 && (
                  <>
                    <text
                      x={x + w / 2}
                      y={y + h / 2 - 4}
                      textAnchor="middle"
                      fill={ink}
                      fontSize="11.5"
                      fontWeight="700"
                    >
                      {p.width_mm}×{p.height_mm}{p.rotated ? ' R' : ''}
                    </text>
                    <text
                      x={x + w / 2}
                      y={y + h / 2 + 11}
                      textAnchor="middle"
                      fill={muted}
                      fontSize="9.5"
                    >
                      #{p.order_no} · {p.sr} · {p.polish}
                    </text>
                  </>
                )}
              </g>
            );
          })}

          {/* Numbered Score-and-Snap Guillotine Cut Lines */}
          {sheet.cut_lines.map((cl) => {
            const x1 = pad + cl.x1 * scale;
            const y1 = pad + cl.y1 * scale;
            const x2 = pad + cl.x2 * scale;
            const y2 = pad + cl.y2 * scale;
            const mx = (x1 + x2) / 2;
            const my = (y1 + y2) / 2;
            return (
              <g key={`cut-${cl.step}`}>
                <line
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  stroke={monochrome ? '#000000' : 'var(--text)'}
                  strokeWidth={cl.stage === 1 ? 1.6 : 1.0}
                  strokeDasharray={cl.stage === 1 ? 'none' : '4 3'}
                  opacity={0.78}
                />
                <circle cx={mx} cy={my} r={8.5} fill={monochrome ? '#000' : 'var(--accent)'} />
                <text
                  x={mx}
                  y={my + 3}
                  textAnchor="middle"
                  fill={monochrome ? '#FFF' : 'var(--accent-ink)'}
                  fontSize="9"
                  fontWeight="700"
                >
                  {cl.step}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
      <div className="row-flex mt-12 small muted">
        <span>{hoverInfo || 'Hover any cut piece for full fabrication & edgework details.'}</span>
        <span className="spacer" />
        <span className="tabular">
          Solid line = Stage 1 Full Guillotine Cut · Dashed = Stage 2/3 Snap Cut · Numbers = Score Sequence
        </span>
      </div>
    </div>
  );
};
