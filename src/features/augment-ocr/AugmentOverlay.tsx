import React, {useEffect, useState} from 'react';
import {augmentApi} from './api';
import {AugmentCardView} from './AugmentCardStrip';
import {useSyncAppTheme} from './useSyncAppTheme';
import type {AugmentRecommendationSnapshot, AugmentServiceStatus} from './types';
import './augment-ocr.css';

export default function AugmentOverlay() {
  const [snapshot, setSnapshot] = useState<AugmentRecommendationSnapshot | null>(null);
  const [status, setStatus] = useState<AugmentServiceStatus | null>(null);

  useSyncAppTheme(status);

  const isPreview = Boolean(snapshot?.previewImageUrl);

  useEffect(() => {
    document.documentElement.classList.add('augment-overlay-mode');
    const blockContextMenu = (e: MouseEvent) => e.preventDefault();
    window.addEventListener('contextmenu', blockContextMenu, true);
    let disposed = false;
    let unlistenSnap = () => {};
    let unlistenStatus = () => {};

    augmentApi
      .getSnapshot()
      .then(initial => {
        if (!disposed && initial) setSnapshot(initial);
      })
      .catch(() => {});

    augmentApi
      .getStatus()
      .then(st => {
        if (!disposed) setStatus(st);
      })
      .catch(() => {});

    augmentApi
      .listenSnapshot(next => {
        if (!disposed) setSnapshot(next);
      })
      .then(stop => {
        if (disposed) stop();
        else unlistenSnap = stop;
      })
      .catch(() => {});

    augmentApi
      .listenStatus(st => {
        if (!disposed) setStatus(st);
      })
      .then(stop => {
        if (disposed) stop();
        else unlistenStatus = stop;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenSnap();
      unlistenStatus();
      window.removeEventListener('contextmenu', blockContextMenu, true);
      document.documentElement.classList.remove('augment-overlay-mode');
    };
  }, []);

  useEffect(() => {
    if (!isPreview) return undefined;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        augmentApi.hideOverlay().catch(() => {});
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isPreview]);

  if (!snapshot || !snapshot.cards.length) {
    return null;
  }

  const handleClose = () => {
    augmentApi.hideOverlay().catch(() => {});
  };

  const overlayContent = (
    <>
      {snapshot.cards.map(card => {
        const box = card.boxNorm;
        const leftPct = box ? `${(box.left * 100).toFixed(2)}%` : `${15 + card.slotIndex * 24}%`;
        const widthPct = box ? `${(box.width * 100).toFixed(2)}%` : '22%';
        return (
          <div
            key={card.slotIndex}
            className="aug-card-slot"
            style={{left: leftPct, width: widthPct}}
          >
            <AugmentCardView card={card} />
          </div>
        );
      })}
    </>
  );

  if (isPreview && snapshot.previewImageUrl) {
    const w = snapshot.previewWidth || 16;
    const h = snapshot.previewHeight || 9;
    return (
      <div className="aug-preview-backdrop">
        <div
          className="aug-preview-stage"
          style={{
            aspectRatio: `${w} / ${h}`,
            width: `min(100vw, calc(100vh * ${w} / ${h}))`,
            height: `min(100vh, calc(100vw * ${h} / ${w}))`,
          }}
        >
          <img className="aug-preview-bg" src={snapshot.previewImageUrl} alt="" draggable={false} />
          <div className="aug-overlay-stage">{overlayContent}</div>
        </div>
        <button
          type="button"
          className="aug-preview-close-btn"
          onClick={handleClose}
          title="按 ESC 關閉全螢幕模擬預覽"
        >
          ✕ 關閉預覽 (ESC)
        </button>
      </div>
    );
  }

  return <div className="aug-overlay-stage">{overlayContent}</div>;
}
