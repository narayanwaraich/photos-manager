/**
 * Pure 2D grid keyboard navigation helper for roving-tabindex photo tiles.
 * Returns `-1` when `total <= 0`.
 */
export function nextIndex({
  key,
  index,
  columns,
  total,
}: {
  key: string;
  index: number;
  columns: number;
  total: number;
}): number {
  const n = Math.trunc(total);
  if (n <= 0) {
    return -1;
  }

  const cols = Math.max(1, Math.trunc(columns));
  const i = Math.max(0, Math.min(n - 1, Math.trunc(index)));
  const rowStart = i - (i % cols);
  const lastIndex = n - 1;
  const lastRowStart = lastIndex - (lastIndex % cols);

  switch (key) {
    case "ArrowLeft":
      return Math.max(0, i - 1);
    case "ArrowRight":
      return Math.min(lastIndex, i + 1);
    case "ArrowUp":
      return i - cols >= 0 ? i - cols : i;
    case "ArrowDown":
      if (i + cols < n) {
        return i + cols;
      }
      return rowStart < lastRowStart ? lastIndex : i;
    case "Home":
      return rowStart;
    case "End":
      return Math.min(lastIndex, rowStart + cols - 1);
    default:
      return i;
  }
}

/**
 * Pure minimal-scroll calculation to keep a focused item inside the viewport.
 */
export function scrollTopToReveal({
  itemTop,
  itemBottom,
  scrollTop,
  viewportHeight,
  padding = 0,
}: {
  itemTop: number;
  itemBottom: number;
  scrollTop: number;
  viewportHeight: number;
  padding?: number;
}): number {
  if (viewportHeight <= 0) {
    return scrollTop;
  }
  const minTop = itemTop - padding;
  const maxBottom = itemBottom + padding;
  if (minTop < scrollTop) {
    return Math.max(0, minTop);
  }
  if (maxBottom > scrollTop + viewportHeight) {
    return Math.max(0, maxBottom - viewportHeight);
  }
  return scrollTop;
}
