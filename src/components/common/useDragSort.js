import {useEffect, useRef, useState} from 'react';
import {navDragLayout} from './navigationOrder';

const SETTLE_MS = 240;

/**
 * Vertical drag sorting that feels like the app's page list: hold a row's handle and the
 * row follows the pointer while the others slide out of its way, then it settles into the
 * gap and `onMove(from, to)` runs. Arrow keys on the handle move one step, Escape cancels.
 *
 * Rows carry `data-sort-row` (the step is measured from the row and the list's row gap).
 */
export default function useDragSort({count, onMove, disabled = false}) {
  const [drag, setDrag] = useState(null);
  const [justSorted, setJustSorted] = useState(false);
  const source = useRef(null);
  const settleTimer = useRef(null);
  const resetFrame = useRef(0);
  const listRef = useRef(null);
  const moveRef = useRef(onMove);
  moveRef.current = onMove;
  const layout = drag ? navDragLayout(drag.fromIndex, count, drag.offset, drag.step) : null;

  useEffect(() => () => {clearTimeout(settleTimer.current); cancelAnimationFrame(resetFrame.current);}, []);

  const stepOf = handle => {
    const row = handle.closest('[data-sort-row]');
    const gap = listRef.current ? parseFloat(getComputedStyle(listRef.current).rowGap || '0') : 0;
    return (row?.offsetHeight ?? 0) + (Number.isFinite(gap) ? gap : 0);
  };

  const settle = (cancel = false) => {
    const active = source.current;
    if (!active || active.phase !== 'dragging') return;
    const target = cancel ? active.fromIndex : navDragLayout(active.fromIndex, count, active.offset, active.step).toIndex;
    const settling = {...active, offset: (target - active.fromIndex) * active.step, phase: 'settling'};
    source.current = settling;
    setDrag(settling);
    settleTimer.current = setTimeout(() => {
      setJustSorted(true);
      if (target !== active.fromIndex) moveRef.current?.(active.fromIndex, target);
      source.current = null;
      setDrag(null);
      // Rows take their new places without animating back from the drag offsets.
      resetFrame.current = requestAnimationFrame(() => {
        resetFrame.current = requestAnimationFrame(() => setJustSorted(false));
      });
    }, SETTLE_MS);
  };

  const follow = event => {
    const active = source.current;
    if (!active || active.phase !== 'dragging' || active.pointerId !== event.pointerId) return;
    const next = {...active, offset: event.clientY - active.startY};
    source.current = next;
    setDrag(next);
  };

  return {
    dragging: Boolean(drag),
    listProps: {ref: listRef, 'data-dragging': drag ? '' : undefined, 'data-just-sorted': justSorted ? '' : undefined},
    rowPhase: index => (drag?.fromIndex === index ? drag.phase : null),
    rowStyle: index => ({
      transform: `translate3d(0,${layout?.offsets[index] ?? 0}px,0) scale(${drag?.fromIndex === index && drag.phase === 'dragging' ? 1.02 : 1})`,
    }),
    handleProps: index => ({
      disabled: disabled || count < 2,
      onPointerDown: event => {
        if (disabled || source.current || event.button !== 0) return;
        event.preventDefault();
        const active = {fromIndex: index, startY: event.clientY, offset: 0, step: stepOf(event.currentTarget), pointerId: event.pointerId, phase: 'dragging'};
        source.current = active;
        setDrag(active);
        event.currentTarget.setPointerCapture(event.pointerId);
      },
      onPointerMove: follow,
      onPointerUp: event => {
        follow(event);
        settle();
        if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
      },
      onPointerCancel: () => settle(true),
      onLostPointerCapture: () => settle(true),
      onKeyDown: event => {
        if (event.key === 'Escape') {settle(true); return;}
        const delta = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0;
        if (disabled || !delta || source.current || index + delta < 0 || index + delta >= count) return;
        event.preventDefault();
        const step = stepOf(event.currentTarget);
        source.current = {fromIndex: index, startY: 0, offset: delta * step, step, phase: 'dragging'};
        settle();
      },
    }),
  };
}
