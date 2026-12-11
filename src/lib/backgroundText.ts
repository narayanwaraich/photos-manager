export interface BackgroundStatusInput {
  enabled: boolean;
  running: "none" | "metadata" | "thumbnails" | string;
  metadata: {
    done: number;
    total: number;
  };
  thumbnails?: {
    done: number;
    total: number;
    stoppedForSpace?: boolean;
  };
  lastErrorCode?: string | null;
}

/**
 * Formats the single-line background status message (TASK-3A A7).
 */
export function backgroundStatusText(
  status: BackgroundStatusInput,
  scanActive = false,
): string {
  if (!status.enabled) {
    return "Paused (background work is off)";
  }

  if (status.lastErrorCode === "exiftool_unavailable") {
    return "Photo details could not be read (ExifTool is not available). Try again";
  }

  if (status.running === "metadata") {
    const done = status.metadata.done.toLocaleString("en-US");
    const total = status.metadata.total.toLocaleString("en-US");
    return `Photo details: ${done} of ${total} ready`;
  }

  if (scanActive) {
    return "Waiting for the scan to finish";
  }

  if (status.metadata.total === 0) {
    return "No photos scanned yet.";
  }

  if (status.metadata.done >= status.metadata.total) {
    return "All photo details are ready";
  }

  const done = status.metadata.done.toLocaleString("en-US");
  const total = status.metadata.total.toLocaleString("en-US");
  return `Photo details: ${done} of ${total} ready`;
}
