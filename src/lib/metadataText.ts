function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

/**
 * Formats wall-clock-as-UTC `dateTakenMs` (D58) with a short hint when it fell back
 * to the file name or file modification time.
 */
export function formatDateTaken(
  dateTakenMs: number | null | undefined,
  dateTakenSource?: string | null,
): string {
  if (dateTakenMs === null || dateTakenMs === undefined || !Number.isFinite(dateTakenMs)) {
    return "—";
  }
  const d = new Date(dateTakenMs);
  if (Number.isNaN(d.getTime())) {
    return "—";
  }
  const base =
    `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())} ` +
    `${pad2(d.getUTCHours())}:${pad2(d.getUTCMinutes())}`;

  if (dateTakenSource === "filename") {
    return `${base} (from the file name)`;
  }
  if (dateTakenSource === "file_mtime") {
    return `${base} (from the file's date)`;
  }
  return base;
}

/**
 * Formats GPS coordinates as signed-letter decimal degrees to five decimal places,
 * e.g. `28.61390° N, 77.20900° E`.
 */
export function formatCoordinates(
  latitude: number | null | undefined,
  longitude: number | null | undefined,
): string {
  if (
    latitude === null ||
    latitude === undefined ||
    longitude === null ||
    longitude === undefined ||
    !Number.isFinite(latitude) ||
    !Number.isFinite(longitude)
  ) {
    return "—";
  }
  const latLetter = latitude >= 0 ? "N" : "S";
  const lonLetter = longitude >= 0 ? "E" : "W";
  return `${Math.abs(latitude).toFixed(5)}° ${latLetter}, ${Math.abs(longitude).toFixed(5)}° ${lonLetter}`;
}

/**
 * Formats camera make, model, and lens model into a concise readable string.
 */
export function formatCamera(
  cameraMake?: string | null,
  cameraModel?: string | null,
  lensModel?: string | null,
): string {
  const make = cameraMake?.trim() ?? "";
  const model = cameraModel?.trim() ?? "";
  const lens = lensModel?.trim() ?? "";

  let body = "";
  if (make && model) {
    body = model.toLowerCase().startsWith(make.toLowerCase()) ? model : `${make} ${model}`;
  } else {
    body = model || make;
  }

  if (body && lens) {
    return `${body} · ${lens}`;
  }
  return body || lens || "—";
}

/**
 * Formats pixel dimensions (`width × height`) or `"—"` when unavailable.
 */
export function formatDimensions(
  width: number | null | undefined,
  height: number | null | undefined,
): string {
  if (
    width === null ||
    width === undefined ||
    height === null ||
    height === undefined ||
    width <= 0 ||
    height <= 0
  ) {
    return "—";
  }
  return `${width} × ${height}`;
}

/**
 * Formats a byte count into B, KB, MB, or GB.
 */
export function formatFileSize(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  if (bytes < 1024) {
    return `${Math.round(bytes)} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}
