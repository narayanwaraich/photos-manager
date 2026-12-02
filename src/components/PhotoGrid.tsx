import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  detectThumbPlatform,
  getAsset,
  listAssets,
  listRoots,
  thumbUrl,
  type AssetDetail,
  type AssetListItem,
  type RootSummary,
} from "../lib/tauri";
import { columnsFor, computeVisibleRange } from "../lib/gridLayout";
import {
  applyRootAvailability,
  buildRootAvailabilityMap,
  clearTileFailure,
  isTileFailed,
  reconcileTileFailures,
  reconcileViewerPreviewFailure,
  recordTileFailure,
  recordViewerPreviewFailure,
  type FailedThumbMap,
  type ViewerPreviewFailure,
} from "../lib/thumbState";

const FOCUS_STYLES = `
.pg-tile-btn {
  width: 160px;
  height: 160px;
  padding: 0;
  border: 1px solid #cbd5e1;
  border-radius: 6px;
  background-color: #e2e8f0;
  overflow: hidden;
  cursor: pointer;
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  color: #1e293b;
  font: inherit;
}
.pg-tile-btn:focus-visible,
.pg-tile-btn.pg-restored-focus:focus,
.pg-btn:focus-visible,
.pg-select:focus-visible {
  outline: 3px solid #1d4ed8;
  outline-offset: 2px;
  z-index: 1;
}
.pg-viewer-btn:focus-visible {
  outline: 3px solid #93c5fd;
  outline-offset: 2px;
}
`;

const TILE_SIZE = 160;
const GRID_GAP = 8;
const ROW_HEIGHT = TILE_SIZE + GRID_GAP;
const OVERSCAN_ROWS = 2;
const PAGE_SIZE = 200;

interface PhotoGridProps {
  refreshSignal?: number;
  liveRoots?: RootSummary[] | null;
  viewerOpen?: boolean;
  onViewerOpenChange?: (open: boolean) => void;
}

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatModifiedDate(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "Unknown date";
  return date.toLocaleString();
}

export function PhotoGrid({
  refreshSignal = 0,
  liveRoots = null,
  viewerOpen = false,
  onViewerOpenChange,
}: PhotoGridProps) {
  const platform = useMemo(() => detectThumbPlatform(), []);

  const [roots, setRoots] = useState<RootSummary[]>([]);
  const [selectedRootId, setSelectedRootId] = useState<string>("");

  const [items, setItems] = useState<AssetListItem[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [loadingInitial, setLoadingInitial] = useState<boolean>(true);
  const [loadingMore, setLoadingMore] = useState<boolean>(false);
  const [listError, setListError] = useState<string | null>(null);

  const [scrollTop, setScrollTop] = useState<number>(0);
  const [containerWidth, setContainerWidth] = useState<number>(800);
  const [viewportHeight, setViewportHeight] = useState<number>(480);

  const [loadedThumbs, setLoadedThumbs] = useState<Record<string, true>>({});
  const [failedThumbs, setFailedThumbs] = useState<FailedThumbMap>({});

  // Viewer state
  const [viewerIndex, setViewerIndex] = useState<number | null>(null);
  const [viewerDetail, setViewerDetail] = useState<AssetDetail | null>(null);
  const [viewerDetailError, setViewerDetailError] = useState<string | null>(null);
  const [viewerPreviewFailure, setViewerPreviewFailure] =
    useState<ViewerPreviewFailure | null>(null);
  const [pendingFocusAssetId, setPendingFocusAssetId] = useState<string | null>(null);
  const [restoredFocusAssetId, setRestoredFocusAssetId] = useState<string | null>(null);

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const closeButtonRef = useRef<HTMLButtonElement | null>(null);
  const tileButtonRefs = useRef<Map<string, HTMLButtonElement>>(new Map());
  const lastViewedAssetIdRef = useRef<string | null>(null);
  const wasViewerOpenRef = useRef<boolean>(false);
  const requestSeqRef = useRef<number>(0);

  const fetchRootsList = useCallback(async () => {
    const res = await listRoots();
    if (res.status === "ok") {
      setRoots(res.data);
    }
  }, []);

  const loadFirstPage = useCallback(async (rootFilter: string) => {
    const seq = ++requestSeqRef.current;
    setLoadingInitial(true);
    setLoadingMore(false);
    setListError(null);

    const res = await listAssets({
      rootId: rootFilter === "" ? undefined : rootFilter,
      limit: PAGE_SIZE,
    });
    if (seq !== requestSeqRef.current) return;

    if (res.status === "ok") {
      setItems(res.data.items);
      setNextCursor(res.data.nextCursor);
      setScrollTop(0);
      if (scrollContainerRef.current) {
        scrollContainerRef.current.scrollTop = 0;
      }
    } else {
      setItems([]);
      setNextCursor(null);
      setListError(res.error.message);
    }
    setLoadingInitial(false);
  }, []);

  const loadNextPage = useCallback(async () => {
    if (loadingInitial || loadingMore || nextCursor === null) return;
    const seq = requestSeqRef.current;
    setLoadingMore(true);

    const res = await listAssets({
      rootId: selectedRootId === "" ? undefined : selectedRootId,
      cursor: nextCursor,
      limit: PAGE_SIZE,
    });
    if (seq !== requestSeqRef.current) return;

    if (res.status === "ok") {
      setItems((prev) => [...prev, ...res.data.items]);
      setNextCursor(res.data.nextCursor);
    } else {
      setListError(res.error.message);
    }
    setLoadingMore(false);
  }, [loadingInitial, loadingMore, nextCursor, selectedRootId]);

  useEffect(() => {
    if (liveRoots === null) {
      void fetchRootsList();
    }
  }, [fetchRootsList, refreshSignal, liveRoots]);

  useEffect(() => {
    void loadFirstPage(selectedRootId);
  }, [loadFirstPage, selectedRootId, refreshSignal]);

  const effectiveRoots = liveRoots ?? roots;
  const availabilityByRoot = useMemo(
    () => buildRootAvailabilityMap(effectiveRoots),
    [effectiveRoots],
  );
  const reconciledItems = useMemo(
    () => applyRootAvailability(items, availabilityByRoot),
    [items, availabilityByRoot],
  );

  // Measure scroll container width/height for manual windowing
  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;

    const updateSize = () => {
      setContainerWidth(el.clientWidth || 800);
      setViewportHeight(el.clientHeight || 480);
    };
    updateSize();

    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(() => updateSize());
      observer.observe(el);
      return () => observer.disconnect();
    }
    return undefined;
  }, [reconciledItems.length, listError, loadingInitial]);

  const columns = useMemo(
    () => columnsFor(containerWidth, TILE_SIZE, GRID_GAP),
    [containerWidth],
  );

  const visibleRange = useMemo(
    () =>
      computeVisibleRange({
        scrollTop,
        viewportHeight,
        rowHeight: ROW_HEIGHT,
        columns,
        total: reconciledItems.length,
        overscanRows: OVERSCAN_ROWS,
      }),
    [scrollTop, viewportHeight, columns, reconciledItems.length],
  );

  // Clear tile failure flags when items leave the visible window or recover from offline
  useEffect(() => {
    setFailedThumbs((prev) =>
      reconcileTileFailures(
        prev,
        reconciledItems,
        visibleRange.firstIndex,
        visibleRange.lastIndex,
      ),
    );
  }, [reconciledItems, visibleRange.firstIndex, visibleRange.lastIndex]);

  // Trigger next keyset page when nearing the end of currently loaded items
  useEffect(() => {
    if (nextCursor === null || loadingInitial || loadingMore || listError) return;
    const threshold = Math.max(columns * 4, 40);
    if (visibleRange.lastIndex >= reconciledItems.length - threshold) {
      void loadNextPage();
    }
  }, [
    visibleRange.lastIndex,
    reconciledItems.length,
    columns,
    nextCursor,
    loadingInitial,
    loadingMore,
    listError,
    loadNextPage,
  ]);

  // Notify parent when viewer opens/closes so background gets `inert`
  useEffect(() => {
    const isOpen = viewerIndex !== null;
    onViewerOpenChange?.(isOpen);

    if (isOpen && !wasViewerOpenRef.current) {
      setPendingFocusAssetId(null);
      setRestoredFocusAssetId(null);
      // Focus close button inside dialog on initial open
      requestAnimationFrame(() => {
        closeButtonRef.current?.focus();
      });
    } else if (!isOpen && wasViewerOpenRef.current) {
      // Queue focus restoration until App commits `inert={false}` on <main>
      setPendingFocusAssetId(lastViewedAssetIdRef.current);
    }
    wasViewerOpenRef.current = isOpen;
  }, [viewerIndex, onViewerOpenChange]);

  // Restore focus (and scroll into view if navigated via Previous/Next) once background is no longer inert
  useEffect(() => {
    if (!pendingFocusAssetId || viewerOpen) {
      return;
    }

    const el = scrollContainerRef.current;
    if (!el || el.closest("[inert]")) {
      return;
    }

    const idx = reconciledItems.findIndex((it) => it.assetId === pendingFocusAssetId);
    if (idx === -1) {
      setPendingFocusAssetId(null);
      el.focus();
      return;
    }

    const row = Math.floor(idx / columns);
    const rowTop = row * ROW_HEIGHT;
    const rowBottom = rowTop + TILE_SIZE;
    const innerHeight = Math.max(TILE_SIZE, el.clientHeight - GRID_GAP * 2);

    if (rowTop < el.scrollTop) {
      el.scrollTop = rowTop;
      setScrollTop(rowTop);
      return;
    }
    if (rowBottom > el.scrollTop + innerHeight) {
      const nextScrollTop = Math.max(0, rowBottom - innerHeight);
      el.scrollTop = nextScrollTop;
      setScrollTop(nextScrollTop);
      return;
    }

    const btn = tileButtonRefs.current.get(pendingFocusAssetId);
    if (!btn) {
      return;
    }

    setRestoredFocusAssetId(pendingFocusAssetId);
    btn.focus({ preventScroll: true });
    setPendingFocusAssetId(null);
  }, [
    pendingFocusAssetId,
    viewerOpen,
    reconciledItems,
    columns,
    visibleRange.firstIndex,
    visibleRange.lastIndex,
  ]);

  const activeViewerItem =
    viewerIndex !== null && viewerIndex >= 0 && viewerIndex < reconciledItems.length
      ? reconciledItems[viewerIndex]
      : null;

  const viewerPreviewFailed =
    activeViewerItem !== null &&
    reconcileViewerPreviewFailure(viewerPreviewFailure, activeViewerItem) !== null;

  // Reconcile preview failure whenever active viewer item or its availability changes
  useEffect(() => {
    setViewerPreviewFailure((prev) =>
      reconcileViewerPreviewFailure(prev, activeViewerItem),
    );
    if (activeViewerItem) {
      lastViewedAssetIdRef.current = activeViewerItem.assetId;
    }
  }, [activeViewerItem]);

  // Fetch `get_asset` details when active viewer asset changes
  const activeViewerAssetId = activeViewerItem?.assetId ?? null;
  useEffect(() => {
    if (!activeViewerAssetId) {
      setViewerDetail(null);
      setViewerDetailError(null);
      return;
    }
    setViewerDetail(null);
    setViewerDetailError(null);

    let cancelled = false;
    void getAsset(activeViewerAssetId).then((res) => {
      if (cancelled) return;
      if (res.status === "ok") {
        setViewerDetail(res.data);
      } else {
        setViewerDetailError(res.error.message);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [activeViewerAssetId]);

  // Keyboard navigation in viewer: Escape to close, Left/Right through loaded list
  useEffect(() => {
    if (viewerIndex === null) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setViewerIndex(null);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setViewerIndex((prev) => (prev !== null && prev > 0 ? prev - 1 : prev));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        setViewerIndex((prev) =>
          prev !== null && prev < reconciledItems.length - 1 ? prev + 1 : prev,
        );
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [viewerIndex, reconciledItems.length]);

  const totalRows = reconciledItems.length > 0 ? Math.ceil(reconciledItems.length / columns) : 0;
  const totalHeight = totalRows > 0 ? totalRows * ROW_HEIGHT - GRID_GAP : 0;

  const renderedRows: number[] = [];
  if (visibleRange.lastIndex >= visibleRange.firstIndex) {
    const startRow = Math.floor(visibleRange.firstIndex / columns);
    const endRow = Math.floor(visibleRange.lastIndex / columns);
    for (let r = startRow; r <= endRow; r += 1) {
      renderedRows.push(r);
    }
  }

  const handleOpenViewer = (index: number, assetId: string) => {
    lastViewedAssetIdRef.current = assetId;
    setViewerIndex(index);
  };

  return (
    <section
      aria-label="Photo library"
      style={{
        marginTop: "1.5rem",
        padding: "1rem",
        border: "1px solid #cbd5e1",
        borderRadius: "8px",
        backgroundColor: "#ffffff",
      }}
    >
      <style>{FOCUS_STYLES}</style>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: "1rem",
          flexWrap: "wrap",
          marginBottom: "1rem",
        }}
      >
        <div style={{ display: "flex", alignItems: "baseline", gap: "0.75rem" }}>
          <h2 style={{ margin: 0, color: "#0f172a" }}>Photos</h2>
          <span style={{ fontSize: "0.9rem", color: "#334155" }}>
            {reconciledItems.length} loaded{nextCursor !== null ? "+" : ""}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
          <label
            htmlFor="photo-grid-root-filter"
            style={{ fontSize: "0.9rem", fontWeight: 600, color: "#1e293b" }}
          >
            Folder
          </label>
          <select
            id="photo-grid-root-filter"
            className="pg-select"
            value={selectedRootId}
            onChange={(e) => setSelectedRootId(e.target.value)}
            style={{
              padding: "0.4rem 0.6rem",
              border: "1px solid #94a3b8",
              borderRadius: "4px",
              backgroundColor: "#ffffff",
              color: "#0f172a",
            }}
          >
            <option value="">All folders</option>
            {effectiveRoots.map((root) => (
              <option key={root.id} value={root.id}>
                {root.label}
                {root.status === "Offline" ? " (Not available)" : ""}
              </option>
            ))}
          </select>
        </div>
      </div>

      {listError && (
        <div
          role="alert"
          style={{
            padding: "1rem",
            marginBottom: "1rem",
            backgroundColor: "#fef2f2",
            border: "1px solid #fecaca",
            borderRadius: "6px",
            color: "#991b1b",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "1rem",
          }}
        >
          <span>{listError}</span>
          <button
            type="button"
            className="pg-btn"
            onClick={() => void loadFirstPage(selectedRootId)}
            style={{
              padding: "0.4rem 0.85rem",
              backgroundColor: "#ffffff",
              color: "#991b1b",
              border: "1px solid #dc2626",
              borderRadius: "4px",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            Retry
          </button>
        </div>
      )}

      {loadingInitial && !listError && reconciledItems.length === 0 && (
        <p style={{ color: "#334155", margin: "2rem 0" }}>Loading photos…</p>
      )}

      {!loadingInitial && !listError && reconciledItems.length === 0 && (
        <p style={{ color: "#334155", margin: "2rem 0" }}>
          {selectedRootId === ""
            ? "No photos yet. Add a folder and press Scan."
            : "No supported photos in this folder yet."}
        </p>
      )}

      {reconciledItems.length > 0 && (
        <div
          ref={scrollContainerRef}
          aria-label="Photo grid"
          tabIndex={-1}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
          style={{
            height: "60vh",
            minHeight: "360px",
            overflowY: "auto",
            border: "1px solid #e2e8f0",
            borderRadius: "6px",
            padding: "8px",
            backgroundColor: "#f8fafc",
          }}
        >
          <div style={{ position: "relative", height: `${totalHeight}px`, width: "100%" }}>
            {renderedRows.map((rowIndex) => {
              const rowStart = rowIndex * columns;
              const rowEnd = Math.min(reconciledItems.length, rowStart + columns);
              const rowItems = reconciledItems.slice(rowStart, rowEnd);

              return (
                <div
                  key={rowIndex}
                  style={{
                    position: "absolute",
                    top: `${rowIndex * ROW_HEIGHT}px`,
                    left: 0,
                    right: 0,
                    display: "grid",
                    gridTemplateColumns: `repeat(${columns}, ${TILE_SIZE}px)`,
                    gap: `${GRID_GAP}px`,
                  }}
                >
                  {rowItems.map((item, offset) => {
                    const itemIndex = rowStart + offset;
                    const thumbKey = `${item.assetId}:${item.version}`;
                    const isLoaded = Boolean(loadedThumbs[thumbKey]);
                    const isFailed = isTileFailed(failedThumbs, item);
                    const showOfflineUncached = !item.available && isFailed;
                    const showDecodeError = item.hasError || (item.available && isFailed);
                    const shouldRenderImg = !item.hasError && !isFailed;

                    return (
                      <button
                        key={item.assetId}
                        type="button"
                        ref={(node) => {
                          if (node) {
                            tileButtonRefs.current.set(item.assetId, node);
                          } else {
                            tileButtonRefs.current.delete(item.assetId);
                          }
                        }}
                        className={
                          restoredFocusAssetId === item.assetId
                            ? "pg-tile-btn pg-restored-focus"
                            : "pg-tile-btn"
                        }
                        aria-label={item.name}
                        onClick={() => handleOpenViewer(itemIndex, item.assetId)}
                        onBlur={() => {
                          if (restoredFocusAssetId === item.assetId) {
                            setRestoredFocusAssetId(null);
                          }
                        }}
                        style={{
                          backgroundColor: showDecodeError
                            ? "#fef2f2"
                            : showOfflineUncached
                              ? "#fff7ed"
                              : "#e2e8f0",
                        }}
                      >
                        {shouldRenderImg && (
                          <img
                            src={thumbUrl(item.assetId, "thumb_grid", item.version, platform)}
                            alt={item.name}
                            width={TILE_SIZE}
                            height={TILE_SIZE}
                            decoding="async"
                            draggable={false}
                            onLoad={() => {
                              setLoadedThumbs((prev) =>
                                prev[thumbKey] ? prev : { ...prev, [thumbKey]: true },
                              );
                              setFailedThumbs((prev) => clearTileFailure(prev, item));
                            }}
                            onError={() => {
                              setFailedThumbs((prev) => recordTileFailure(prev, item));
                            }}
                            style={{
                              width: "100%",
                              height: "100%",
                              objectFit: "cover",
                              display: "block",
                              opacity: isLoaded ? 1 : 0,
                            }}
                          />
                        )}

                        {showDecodeError && (
                          <span
                            style={{
                              padding: "0.5rem",
                              fontSize: "0.82rem",
                              fontWeight: 600,
                              color: "#991b1b",
                            }}
                          >
                            Cannot be displayed
                          </span>
                        )}

                        {showOfflineUncached && (
                          <span
                            style={{
                              padding: "0.5rem",
                              fontSize: "0.8rem",
                              fontWeight: 600,
                              color: "#7c2d12",
                            }}
                          >
                            Not available while the folder is offline
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              );
            })}
          </div>
          {loadingMore && (
            <p style={{ color: "#334155", margin: "0.75rem 0", textAlign: "center" }}>
              Loading more photos…
            </p>
          )}
        </div>
      )}

      {activeViewerItem &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="photo-viewer-title"
            style={{
              position: "fixed",
              inset: 0,
              zIndex: 1000,
              backgroundColor: "#0f172a",
              color: "#f8fafc",
              display: "flex",
              flexDirection: "column",
              fontFamily: "system-ui, sans-serif",
            }}
          >
            <header
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: "1rem",
                padding: "0.75rem 1.25rem",
                borderBottom: "1px solid #334155",
              }}
            >
              <div style={{ minWidth: 0 }}>
                <h1
                  id="photo-viewer-title"
                  style={{
                    margin: 0,
                    fontSize: "1.05rem",
                    fontWeight: 600,
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {viewerDetail?.name ?? activeViewerItem.name}
                </h1>
                <div style={{ fontSize: "0.85rem", color: "#cbd5e1", marginTop: "0.2rem" }}>
                  {(viewerDetail?.format ?? activeViewerItem.format ?? "Unknown").toUpperCase()}
                  {viewerDetail && (
                    <>
                      {" · "}
                      {formatByteSize(viewerDetail.sizeBytes)}
                      {" · "}
                      {formatModifiedDate(viewerDetail.modifiedAtMs)}
                      {" · "}
                      {viewerDetail.rootName}
                    </>
                  )}
                  {viewerDetailError && ` · ${viewerDetailError}`}
                </div>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
                <button
                  type="button"
                  className="pg-viewer-btn"
                  disabled={viewerIndex === 0}
                  onClick={() =>
                    setViewerIndex((prev) => (prev !== null && prev > 0 ? prev - 1 : prev))
                  }
                  style={{
                    padding: "0.4rem 0.8rem",
                    backgroundColor: "#1e293b",
                    color: viewerIndex === 0 ? "#64748b" : "#f8fafc",
                    border: "1px solid #475569",
                    borderRadius: "4px",
                    cursor: viewerIndex === 0 ? "not-allowed" : "pointer",
                  }}
                >
                  Previous
                </button>
                <button
                  type="button"
                  className="pg-viewer-btn"
                  disabled={viewerIndex === reconciledItems.length - 1}
                  onClick={() =>
                    setViewerIndex((prev) =>
                      prev !== null && prev < reconciledItems.length - 1 ? prev + 1 : prev,
                    )
                  }
                  style={{
                    padding: "0.4rem 0.8rem",
                    backgroundColor: "#1e293b",
                    color: viewerIndex === reconciledItems.length - 1 ? "#64748b" : "#f8fafc",
                    border: "1px solid #475569",
                    borderRadius: "4px",
                    cursor: viewerIndex === reconciledItems.length - 1 ? "not-allowed" : "pointer",
                  }}
                >
                  Next
                </button>
                <button
                  ref={closeButtonRef}
                  type="button"
                  className="pg-viewer-btn"
                  onClick={() => setViewerIndex(null)}
                  style={{
                    padding: "0.4rem 0.9rem",
                    backgroundColor: "#334155",
                    color: "#f8fafc",
                    border: "1px solid #64748b",
                    borderRadius: "4px",
                    cursor: "pointer",
                    fontWeight: 600,
                  }}
                >
                  Close (Esc)
                </button>
              </div>
            </header>

            <div
              style={{
                flex: 1,
                minHeight: 0,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                padding: "1.25rem",
              }}
            >
              {activeViewerItem.hasError || (activeViewerItem.available && viewerPreviewFailed) ? (
                <p style={{ fontSize: "1rem", color: "#fecaca" }}>Cannot be displayed</p>
              ) : !activeViewerItem.available && viewerPreviewFailed ? (
                <p style={{ fontSize: "1rem", color: "#fed7aa" }}>
                  Not available while the folder is offline
                </p>
              ) : (
                <img
                  src={thumbUrl(
                    activeViewerItem.assetId,
                    "preview",
                    activeViewerItem.version,
                    platform,
                  )}
                  alt={activeViewerItem.name}
                  decoding="async"
                  draggable={false}
                  onLoad={() => setViewerPreviewFailure(null)}
                  onError={() =>
                    setViewerPreviewFailure(recordViewerPreviewFailure(activeViewerItem))
                  }
                  style={{
                    maxWidth: "100%",
                    maxHeight: "100%",
                    objectFit: "contain",
                    display: "block",
                  }}
                />
              )}
            </div>
          </div>,
          document.body,
        )}
    </section>
  );
}
