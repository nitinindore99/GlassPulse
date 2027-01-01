import React from 'react';

interface BarItem {
  label: string;
  value: number;
}

export const GreenBarChart: React.FC<{ data: BarItem[]; unit?: string; height?: number }> = ({
  data,
  unit = '',
  height = 190,
}) => {
  const maxVal = Math.max(...data.map((d) => d.value), 1);
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10, minHeight: height }}>
      {data.map((d, i) => {
        const pct = Math.max((d.value / maxVal) * 100, d.value > 0 ? 4 : 0);
        return (
          <div key={`${d.label}-${i}`} style={{ display: 'grid', gridTemplateColumns: '125px 1fr 78px', gap: 10, alignItems: 'center' }}>
            <span className="small muted" style={{ whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {d.label}
            </span>
            <div style={{ height: 12, borderRadius: 999, background: 'var(--surface-subtle)', overflow: 'hidden' }}>
              <div
                style={{
                  width: `${pct}%`,
                  height: '100%',
                  borderRadius: 999,
                  background: 'var(--accent)',
                  transition: 'width 260ms ease',
                }}
              />
            </div>
            <span className="small tabular" style={{ textAlign: 'right', fontWeight: 600 }}>
              {d.value.toLocaleString('en-IN')} {unit}
            </span>
          </div>
        );
      })}
    </div>
  );
};

export const TrendLineSvg: React.FC<{ labels: string[]; values: number[] }> = ({ labels, values }) => {
  const w = 520;
  const h = 160;
  const padX = 28;
  const padY = 20;
  const maxV = Math.max(...values, 1);
  const stepX = values.length > 1 ? (w - padX * 2) / (values.length - 1) : 0;
  const pts = values.map((v, i) => {
    const x = padX + i * stepX;
    const y = h - padY - (v / maxV) * (h - padY * 2);
    return `${x},${y}`;
  });
  const area = `${padX},${h - padY} ${pts.join(' ')} ${padX + (values.length - 1) * stepX},${h - padY}`;

  return (
    <svg viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: 180, display: 'block' }} role="img" aria-label="Production trend chart">
      <line x1={padX} y1={h - padY} x2={w - padX} y2={h - padY} stroke="var(--border)" strokeWidth="1" />
      <polygon points={area} fill="var(--accent-soft)" />
      <polyline points={pts.join(' ')} fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinejoin="round" strokeLinecap="round" />
      {values.map((v, i) => {
        const x = padX + i * stepX;
        const y = h - padY - (v / maxV) * (h - padY * 2);
        return (
          <g key={i}>
            <circle cx={x} cy={y} r="3.5" fill="var(--accent)" />
            <text x={x} y={h - 4} textAnchor="middle" fill="var(--text-soft)" fontSize="10">
              {labels[i] ?? ''}
            </text>
          </g>
        );
      })}
    </svg>
  );
};
