const ONE_MB = 1_000_000;
const ONE_GB = 1_000_000_000;

function formatDecimalSize(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (safe === 0) {
    return "0 MB";
  }
  if (safe < ONE_GB) {
    const mb = Math.round(safe / ONE_MB);
    return `${mb} MB`;
  }
  const gb = safe / ONE_GB;
  const rounded = Math.round(gb * 10) / 10;
  return `${Number.isInteger(rounded) ? rounded.toFixed(0) : rounded.toFixed(1)} GB`;
}

/**
 * Formats thumbnail cache usage and cap in decimal units (1 GB = 1,000,000,000 bytes, TASK-2B B r).
 */
export function cacheText(usedBytes: number, capBytes: number): string {
  return `${formatDecimalSize(usedBytes)} of ${formatDecimalSize(capBytes)}`;
}
