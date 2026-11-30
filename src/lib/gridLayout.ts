export interface VisibleRangeInput {
  scrollTop: number;
  viewportHeight: number;
  rowHeight: number;
  columns: number;
  total: number;
  overscanRows: number;
}

export interface VisibleRangeResult {
  firstIndex: number;
  lastIndex: number;
}

/**
 * Pure manual windowing calculation for a uniform-row photo grid (D42).
 * Returns inclusive `[firstIndex, lastIndex]` item indices to mount in the DOM.
 * When `total <= 0`, returns `{ firstIndex: 0, lastIndex: -1 }` so loops/slices yield 0 items.
 */
export function computeVisibleRange({
  scrollTop,
  viewportHeight,
  rowHeight,
  columns,
  total,
  overscanRows,
}: VisibleRangeInput): VisibleRangeResult {
  const safeTotal = Number.isFinite(total) ? Math.max(0, Math.floor(total)) : 0;
  if (safeTotal === 0) {
    return { firstIndex: 0, lastIndex: -1 };
  }

  const safeColumns = Number.isFinite(columns) ? Math.max(1, Math.floor(columns)) : 1;
  const safeRowHeight = Number.isFinite(rowHeight) && rowHeight > 0 ? rowHeight : 1;
  const safeViewport = Number.isFinite(viewportHeight) ? Math.max(0, viewportHeight) : 0;
  const safeScrollTop = Number.isFinite(scrollTop) ? Math.max(0, scrollTop) : 0;
  const safeOverscan = Number.isFinite(overscanRows) ? Math.max(0, Math.floor(overscanRows)) : 0;

  const totalRows = Math.ceil(safeTotal / safeColumns);
  const visibleStartRow = Math.floor(safeScrollTop / safeRowHeight);
  const bottomY = safeViewport > 0 ? safeScrollTop + safeViewport - 1 : safeScrollTop;
  const visibleEndRow = Math.max(visibleStartRow, Math.floor(bottomY / safeRowHeight));

  const startRow = Math.max(0, Math.min(totalRows - 1, visibleStartRow - safeOverscan));
  const endRow = Math.min(totalRows - 1, visibleEndRow + safeOverscan);

  const firstIndex = startRow * safeColumns;
  const lastIndex = Math.min(safeTotal - 1, (endRow + 1) * safeColumns - 1);

  return { firstIndex, lastIndex };
}

/**
 * Computes how many fixed-size tiles fit across `containerWidth` with `gap` px spacing.
 * Never returns fewer than 1 column.
 */
export function columnsFor(containerWidth: number, tileSize: number, gap: number): number {
  if (!Number.isFinite(containerWidth) || !Number.isFinite(tileSize) || tileSize <= 0) {
    return 1;
  }
  const safeGap = Number.isFinite(gap) && gap >= 0 ? gap : 0;
  if (containerWidth <= tileSize) {
    return 1;
  }
  return Math.max(1, Math.floor((containerWidth + safeGap) / (tileSize + safeGap)));
}
