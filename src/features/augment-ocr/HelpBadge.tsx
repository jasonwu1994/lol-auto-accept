import React from 'react';
import './augment-ocr.css';

export function HelpBadge({
  label,
  title,
  lines,
  align = 'center',
}: {
  label: string;
  title: string;
  lines: string[];
  align?: 'center' | 'left' | 'right';
}) {
  return (
    <span className="aug-help-wrap">
      <button type="button" className="aug-help-btn" aria-label={label}>
        ?
      </button>
      <span
        className={`aug-help-tooltip${align === 'center' ? '' : ` is-${align}`}`}
        role="tooltip"
      >
        <strong>{title}</strong>
        {lines.map((line, i) => (
          <span key={i} className="aug-help-line">
            {line}
          </span>
        ))}
      </span>
    </span>
  );
}
