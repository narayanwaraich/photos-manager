import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  getBackgroundStatus,
  setBackgroundWork,
  startBackgroundWork,
  type BackgroundStatus,
} from "../lib/tauri";
import { backgroundStatusText } from "../lib/backgroundText";

interface BackgroundStatusProps {
  scanActive?: boolean;
  onStatusUpdated?: (status: BackgroundStatus) => void;
}

const DEFAULT_BG_STATUS: BackgroundStatus = {
  enabled: true,
  running: "none",
  metadata: { done: 0, total: 0 },
  thumbnails: { done: 0, total: 0, stoppedForSpace: false },
  lastErrorCode: null,
};

export function BackgroundStatus({
  scanActive = false,
  onStatusUpdated,
}: BackgroundStatusProps) {
  const [status, setStatus] = useState<BackgroundStatus>(DEFAULT_BG_STATUS);
  const [saving, setSaving] = useState(false);

  const fetchStatus = useCallback(async () => {
    const res = await getBackgroundStatus();
    if (res.status === "ok") {
      setStatus(res.data);
      onStatusUpdated?.(res.data);
    }
  }, [onStatusUpdated]);

  useEffect(() => {
    void fetchStatus();
  }, [fetchStatus]);

  // Listen to low-volume backend status notices (at most 1/s) and run a 5 s visible-only fallback poll
  // (same visibility pattern as LibraryFolders, never polling faster than every 5 s).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void listen("background-status-changed", () => {
      if (!cancelled) {
        void fetchStatus();
      }
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // Non-Tauri environment fallback relies on visible-only 5 s polling.
      });

    let timer: ReturnType<typeof setInterval> | null = null;
    const startPolling = () => {
      if (timer !== null) return;
      timer = setInterval(() => {
        if (document.visibilityState === "visible") {
          void fetchStatus();
        }
      }, 5000);
    };
    const stopPolling = () => {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
      }
    };
    const onVisChange = () => {
      if (document.visibilityState === "visible") {
        void fetchStatus();
        startPolling();
      } else {
        stopPolling();
      }
    };

    if (document.visibilityState === "visible") {
      startPolling();
    }
    document.addEventListener("visibilitychange", onVisChange);

    return () => {
      cancelled = true;
      unlisten?.();
      stopPolling();
      document.removeEventListener("visibilitychange", onVisChange);
    };
  }, [fetchStatus]);

  const handleToggle = async (enabled: boolean) => {
    setSaving(true);
    const res = await setBackgroundWork(enabled);
    if (res.status === "ok") {
      await fetchStatus();
    }
    setSaving(false);
  };

  const handleTryAgain = async () => {
    setSaving(true);
    await startBackgroundWork();
    await fetchStatus();
    setSaving(false);
  };

  const line = backgroundStatusText(status, scanActive);
  const showRetry = status.enabled && status.lastErrorCode === "exiftool_unavailable";

  return (
    <div
      style={{
        marginTop: "0.65rem",
        paddingTop: "0.65rem",
        borderTop: "1px solid #e2e8f0",
        display: "flex",
        alignItems: "center",
        gap: "0.75rem",
        flexWrap: "wrap",
        fontSize: "0.9rem",
        color: "#334155",
      }}
    >
      <label style={{ display: "flex", alignItems: "center", gap: "0.4rem", cursor: "pointer" }}>
        <input
          type="checkbox"
          checked={status.enabled}
          disabled={saving}
          onChange={(e) => void handleToggle(e.target.checked)}
        />
        <span>Prepare photo details and thumbnails in the background</span>
      </label>
      <span style={{ color: "#475569" }}>{line}</span>
      {showRetry && (
        <button
          type="button"
          disabled={saving}
          onClick={() => void handleTryAgain()}
          style={{
            padding: "0.2rem 0.6rem",
            border: "1px solid #94a3b8",
            borderRadius: "4px",
            backgroundColor: "#ffffff",
            color: "#0f172a",
            cursor: "pointer",
            fontSize: "0.85rem",
          }}
        >
          Try again
        </button>
      )}
    </div>
  );
}
