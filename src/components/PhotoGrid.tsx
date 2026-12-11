import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  countAssets,
  detectThumbPlatform,
  getAsset,
  getBackgroundStatus,
  getThumbnailStats,
  listAssets,
  listRoots,
  setWantedThumbnails,
  thumbUrl,
  type AssetDetail,
  type AssetListItem,
  type BackgroundStatus,
  type RootSummary,
  type ThumbnailStats,
} from "../lib/tauri";
import { listen } from "@tauri-apps/api/event";
import {
  filtersToRequest,
  hasAnySearchFilter,
  incompleteBannerText,
  listIdentityKey,
  type LibraryScope,
  type SearchFilters,
} from "../lib/filterChips";
import { SearchBar } from "./SearchBar";
import { columnsFor, computeVisibleRange } from "../lib/gridLayout";
import {
  formatCamera,
  formatCoordinates,
  formatDateTaken,
  formatDimensions,
  formatFileSize,
} from "../lib/metadataText";
import { isStale, windowsForRange, windowsToKeep } from "../lib/gridWindows";
import { buildWantedList } from "../lib/wantedList";
import { summariseFrames, type FrameSummary } from "../lib/frameMeter";
import { nextIndex, scrollTopToReveal } from "../lib/gridKeys";
import type { LibrarySelection } from "./FolderTree";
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
const WINDOW_SIZE = 200;
const MAX_LOADED_WINDOWS = 40;
const MAX_IN_FLIGHT_WINDOWS = 2;
const WANTED_DEBOUNCE_MS = 100;

let nextWantedSeqCounter = 0;
function allocateWantedSeq(): number {
  nextWantedSeqCounter += 1;
  return nextWantedSeqCounter;
}

type WindowMap = Record<number, AssetListItem[]>;

interface PhotoGridProps {
  refreshSignal?: number;
  liveRoots?: RootSummary[] | null;
  filter?: LibrarySelection;
  viewerOpen?: boolean;
  onViewerOpenChange?: (open: boolean) => void;
}

function formatModifiedDate(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return "Unknown date";
  return date.toLocaleString();
}

export function PhotoGrid({
  refreshSignal = 0,
  liveRoots = null,
  filter = { kind: "all" },
  viewerOpen = false,
  onViewerOpenChange,
}: PhotoGridProps) {
  const platform = useMemo(() => detectThumbPlatform(), []);

  const [roots, setRoots] = useState<RootSummary[]>([]);

  const [searchFilters, setSearchFilters] = useState<SearchFilters>({});
  const [bgStatus, setBgStatus] = useState<BackgroundStatus | null>(null);
  const [metadataDoneRevision, setMetadataDoneRevision] = useState<number>(0);

  const filterRootId = filter.kind === "root" ? filter.rootId : undefined;
  const filterFolderId = filter.kind === "folder" ? filter.folderId : undefined;
  const hasFilters = useMemo(() => hasAnySearchFilter(searchFilters), [searchFilters]);
  const scope: LibraryScope = useMemo(
    () => ({
      kind: filter.kind,
      rootId: filterRootId,
      folderId: filterFolderId,
    }),
    [filter.kind, filterRootId, filterFolderId],
  );
  const queryRequest = useMemo(
    () => filtersToRequest(scope, searchFilters),
    [scope, searchFilters],
  );
  const filterKey = useMemo(
    () => listIdentityKey(scope, searchFilters),
    [scope, searchFilters],
  );

  const [totalCount, setTotalCount] = useState<number | null>(null);
  const [loadedWindows, setLoadedWindows] = useState<WindowMap>({});
  const [loadingInitial, setLoadingInitial] = useState<boolean>(true);
  const [inFlightCount, setInFlightCount] = useState<number>(0);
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
  const [focusedIndex, setFocusedIndex] = useState<number>(0);

  // Dev-only frame meter & thumbnail queue counters (compiled out of production builds via import.meta.env.DEV)
  const [frameMeterEnabled, setFrameMeterEnabled] = useState<boolean>(false);
  const [frameSummary, setFrameSummary] = useState<FrameSummary>({
    sampleCount: 0,
    avgFps: 0,
    worstFrameMs: 0,
    longFrames: 0,
  });
  const [thumbStats, setThumbStats] = useState<ThumbnailStats | null>(null);

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const closeButtonRef = useRef<HTMLButtonElement | null>(null);
  const tileButtonRefs = useRef<Map<string, HTMLButtonElement>>(new Map());
  const tileButtonByIndexRef = useRef<Map<number, HTMLButtonElement>>(new Map());
  const pendingKeyboardFocusIndexRef = useRef<number | null>(null);
  const lastViewedAssetIdRef = useRef<string | null>(null);
  const wasViewerOpenRef = useRef<boolean>(false);

  const generationRef = useRef<number>(0);
  const loadedWindowsRef = useRef<WindowMap>({});
  loadedWindowsRef.current = loadedWindows;
  const inFlightWindowsRef = useRef<Set<number>>(new Set());
  const viewportCenterWindowRef = useRef<number>(0);
  const neededWindowsRef = useRef<number[]>([]);
  const activeFilterRef = useRef(queryRequest);
  activeFilterRef.current = queryRequest;

  const frameTimestampsRef = useRef<number[]>([]);
  const lastScrollMsRef = useRef<number>(0);
  const rafIdRef = useRef<number | null>(null);
  const wantedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const scrollStopTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const latestWantedRef = useRef<{ key: string; ids: string[] }>({ key: "", ids: [] });
  const lastSentWantedKeyRef = useRef<string | null>(null);

  const fetchRootsList = useCallback(async () => {
    const res = await listRoots();
    if (res.status === "ok") {
      setRoots(res.data);
    }
  }, []);

  const refreshTotalAndReset = useCallback(
    async (nextRequest: typeof queryRequest, resetScroll: boolean) => {
      const gen = ++generationRef.current;
      inFlightWindowsRef.current.clear();
      loadedWindowsRef.current = {};
      setLoadedWindows({});
      setInFlightCount(0);
      setLoadingInitial(true);
      setListError(null);
      if (resetScroll) {
        setFocusedIndex(0);
        pendingKeyboardFocusIndexRef.current = null;
        setScrollTop(0);
        if (scrollContainerRef.current) {
          scrollContainerRef.current.scrollTop = 0;
        }
      }

      const res = await countAssets(nextRequest);
      if (isStale(gen, generationRef.current)) return;

      if (res.status === "ok") {
        setTotalCount(res.data);
      } else {
        setTotalCount(0);
        setListError(res.error.message);
      }
      setLoadingInitial(false);
    },
    [],
  );

  useEffect(() => {
    if (liveRoots === null) {
      void fetchRootsList();
    }
  }, [fetchRootsList, refreshSignal, liveRoots]);

  const prevBgRunningRef = useRef<string>("none");
  useEffect(() => {
    let active = true;
    const pollStatus = async () => {
      if (document.visibilityState === "hidden") return;
      const res = await getBackgroundStatus();
      if (!active || res.status !== "ok") return;
      setBgStatus(res.data);
      if (prevBgRunningRef.current === "metadata" && res.data.running !== "metadata") {
        setMetadataDoneRevision((prev) => prev + 1);
      }
      prevBgRunningRef.current = res.data.running;
    };

    void pollStatus();
    let unlisten: (() => void) | undefined;
    void listen("background-status-changed", () => {
      void pollStatus();
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    const timer = setInterval(() => {
      void pollStatus();
    }, 5000);
    return () => {
      active = false;
      clearInterval(timer);
      if (unlisten) unlisten();
    };
  }, [refreshSignal]);

  const prevFilterKeyRef = useRef<string>(filterKey);
  useEffect(() => {
    const filterChanged = prevFilterKeyRef.current !== filterKey;
    prevFilterKeyRef.current = filterKey;
    void refreshTotalAndReset(queryRequest, filterChanged);
  }, [refreshTotalAndReset, filterKey, queryRequest, refreshSignal]);

  const effectiveRoots = liveRoots ?? roots;
  const availabilityByRoot = useMemo(
    () => buildRootAvailabilityMap(effectiveRoots),
    [effectiveRoots],
  );

  const reconciledWindows = useMemo<WindowMap>(() => {
    let anyChanged = false;
    const next: WindowMap = {};
    for (const [winKey, items] of Object.entries(loadedWindows)) {
      const updated = applyRootAvailability(items, availabilityByRoot);
      if (updated !== items) {
        anyChanged = true;
      }
      next[Number(winKey)] = updated;
    }
    return anyChanged ? next : loadedWindows;
  }, [loadedWindows, availabilityByRoot]);

  const safeTotal = totalCount ?? 0;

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
  }, [safeTotal, listError, loadingInitial]);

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
        total: safeTotal,
        overscanRows: OVERSCAN_ROWS,
      }),
    [scrollTop, viewportHeight, columns, safeTotal],
  );

  const strictVisibleRange = useMemo(
    () =>
      computeVisibleRange({
        scrollTop,
        viewportHeight,
        rowHeight: ROW_HEIGHT,
        columns,
        total: safeTotal,
        overscanRows: 0,
      }),
    [scrollTop, viewportHeight, columns, safeTotal],
  );

  const neededWindows = useMemo(() => {
    const base = windowsForRange({
      firstIndex: visibleRange.firstIndex,
      lastIndex: visibleRange.lastIndex,
      total: safeTotal,
      windowSize: WINDOW_SIZE,
    });
    if (viewerIndex !== null && viewerIndex >= 0 && viewerIndex < safeTotal) {
      const viewerWin = Math.floor(viewerIndex / WINDOW_SIZE);
      if (!base.includes(viewerWin)) {
        return [viewerWin, ...base];
      }
    }
    return base;
  }, [visibleRange.firstIndex, visibleRange.lastIndex, safeTotal, viewerIndex]);

  neededWindowsRef.current = neededWindows;
  viewportCenterWindowRef.current =
    visibleRange.lastIndex >= visibleRange.firstIndex
      ? Math.floor((visibleRange.firstIndex + visibleRange.lastIndex) / 2 / WINDOW_SIZE)
      : 0;

  const scheduleWindows = useCallback(() => {
    if (loadingInitial || listError || safeTotal === 0) {
      return;
    }

    const gen = generationRef.current;
    const currentFilter = activeFilterRef.current;

    while (inFlightWindowsRef.current.size < MAX_IN_FLIGHT_WINDOWS) {
      const nextWin = neededWindowsRef.current.find(
        (w) =>
          !Object.prototype.hasOwnProperty.call(loadedWindowsRef.current, w) &&
          !inFlightWindowsRef.current.has(w),
      );
      if (nextWin === undefined) {
        break;
      }

      inFlightWindowsRef.current.add(nextWin);
      setInFlightCount(inFlightWindowsRef.current.size);

      void listAssets({
        rootId: currentFilter.rootId,
        folderId: currentFilter.folderId,
        filters: currentFilter.filters,
        offset: nextWin * WINDOW_SIZE,
        limit: WINDOW_SIZE,
      }).then((res) => {
        inFlightWindowsRef.current.delete(nextWin);
        setInFlightCount(inFlightWindowsRef.current.size);

        if (isStale(gen, generationRef.current)) {
          return;
        }

        if (res.status === "ok") {
          setLoadedWindows((prev) => {
            const merged: WindowMap = {
              ...prev,
              [nextWin]: res.data.items,
            };
            const allIds = Object.keys(merged).map(Number);
            const keepIds = new Set(
              windowsToKeep({
                loadedWindowIds: allIds,
                viewportCenterWindow: viewportCenterWindowRef.current,
                maxWindows: MAX_LOADED_WINDOWS,
              }),
            );
            const pruned: WindowMap = {};
            for (const id of keepIds) {
              if (Object.prototype.hasOwnProperty.call(merged, id)) {
                pruned[id] = merged[id];
              }
            }
            loadedWindowsRef.current = pruned;
            return pruned;
          });
        } else {
          setListError(res.error.message);
        }

        scheduleWindows();
      });
    }
  }, [loadingInitial, listError, safeTotal]);

  useEffect(() => {
    scheduleWindows();
  }, [scheduleWindows, neededWindows, loadedWindows]);

  const getItemAt = useCallback(
    (index: number): AssetListItem | undefined => {
      if (index < 0 || index >= safeTotal) return undefined;
      const win = Math.floor(index / WINDOW_SIZE);
      const local = index % WINDOW_SIZE;
      return reconciledWindows[win]?.[local];
    },
    [reconciledWindows, safeTotal],
  );

  const wantedIds = useMemo(() => {
    if (safeTotal === 0 || visibleRange.lastIndex < visibleRange.firstIndex) {
      return [];
    }
    const mountedItems: Record<number, AssetListItem | undefined> = {};
    for (let i = visibleRange.firstIndex; i <= visibleRange.lastIndex; i += 1) {
      mountedItems[i] = getItemAt(i);
    }
    return buildWantedList({
      visibleRange: strictVisibleRange,
      overscanRange: visibleRange,
      items: mountedItems,
    });
  }, [safeTotal, strictVisibleRange, visibleRange, getItemAt]);

  const wantedKey = useMemo(() => wantedIds.join(","), [wantedIds]);
  latestWantedRef.current = { key: wantedKey, ids: wantedIds };

  const sendWantedNow = useCallback((key: string, ids: string[]) => {
    if (lastSentWantedKeyRef.current === key) {
      return;
    }
    lastSentWantedKeyRef.current = key;
    const seq = allocateWantedSeq();
    void setWantedThumbnails(seq, ids).catch(() => {
      // Failed wanted-set updates are ignored (queue still serves newest-first).
    });
  }, []);

  // Debounce wanted-set IPC (100 ms) whenever mounted-tile list changes (TASK-2B A2 i).
  useEffect(() => {
    if (wantedTimerRef.current !== null) {
      clearTimeout(wantedTimerRef.current);
    }
    wantedTimerRef.current = setTimeout(() => {
      wantedTimerRef.current = null;
      sendWantedNow(wantedKey, wantedIds);
    }, WANTED_DEBOUNCE_MS);

    return () => {
      if (wantedTimerRef.current !== null) {
        clearTimeout(wantedTimerRef.current);
        wantedTimerRef.current = null;
      }
    };
  }, [wantedKey, wantedIds, sendWantedNow]);

  // Send an empty wanted list on unmount so pending unstarted thumbnails can be dropped.
  useEffect(() => {
    return () => {
      if (scrollStopTimerRef.current !== null) {
        clearTimeout(scrollStopTimerRef.current);
        scrollStopTimerRef.current = null;
      }
      const seq = allocateWantedSeq();
      void setWantedThumbnails(seq, []).catch(() => {});
    };
  }, []);

  // Clear tile failure flags when items leave the visible window or recover from offline
  useEffect(() => {
    const visibleLoaded: AssetListItem[] = [];
    if (safeTotal > 0 && visibleRange.lastIndex >= visibleRange.firstIndex) {
      const start = Math.max(0, visibleRange.firstIndex);
      const end = Math.min(safeTotal - 1, visibleRange.lastIndex);
      for (let i = start; i <= end; i += 1) {
        const item = getItemAt(i);
        if (item) {
          visibleLoaded.push(item);
        }
      }
    }
    setFailedThumbs((prev) =>
      reconcileTileFailures(prev, visibleLoaded, 0, visibleLoaded.length - 1),
    );
  }, [safeTotal, visibleRange.firstIndex, visibleRange.lastIndex, getItemAt]);

  // Notify parent when viewer opens/closes so background gets `inert`
  useEffect(() => {
    const isOpen = viewerIndex !== null;
    onViewerOpenChange?.(isOpen);

    if (isOpen && !wasViewerOpenRef.current) {
      setPendingFocusAssetId(null);
      setRestoredFocusAssetId(null);
      requestAnimationFrame(() => {
        closeButtonRef.current?.focus();
      });
    } else if (!isOpen && wasViewerOpenRef.current) {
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

    let foundIndex = -1;
    for (const [winKey, items] of Object.entries(reconciledWindows)) {
      const localIdx = items.findIndex((it) => it.assetId === pendingFocusAssetId);
      if (localIdx !== -1) {
        foundIndex = Number(winKey) * WINDOW_SIZE + localIdx;
        break;
      }
    }
    if (foundIndex === -1) {
      setPendingFocusAssetId(null);
      el.focus();
      return;
    }

    const row = Math.floor(foundIndex / columns);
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

    setFocusedIndex(foundIndex);
    setRestoredFocusAssetId(pendingFocusAssetId);
    btn.focus({ preventScroll: true });
    setPendingFocusAssetId(null);
  }, [
    pendingFocusAssetId,
    viewerOpen,
    reconciledWindows,
    columns,
    visibleRange.firstIndex,
    visibleRange.lastIndex,
  ]);

  const activeViewerItem =
    viewerIndex !== null && viewerIndex >= 0 && viewerIndex < safeTotal
      ? getItemAt(viewerIndex) ?? null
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

  // Keyboard navigation in viewer: Escape to close, Left/Right through total catalogue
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
          prev !== null && prev < safeTotal - 1 ? prev + 1 : prev,
        );
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [viewerIndex, safeTotal]);

  // Dev-only polling for thumbnail queue counters (compiled out of production builds).
  useEffect(() => {
    if (!import.meta.env.DEV) {
      return undefined;
    }
    let active = true;
    const pollStats = () => {
      if (!active || document.visibilityState === "hidden") return;
      void getThumbnailStats().then((res) => {
        if (active && res.status === "ok") {
          setThumbStats(res.data);
        }
      });
    };
    pollStats();
    const id = setInterval(pollStats, 500);
    return () => {
      active = false;
      clearInterval(id);
    };
  }, []);

  // Stop any active rAF loop when frame meter turns off or component unmounts
  useEffect(() => {
    if (!frameMeterEnabled && rafIdRef.current !== null) {
      cancelAnimationFrame(rafIdRef.current);
      rafIdRef.current = null;
    }
    return () => {
      if (rafIdRef.current !== null) {
        cancelAnimationFrame(rafIdRef.current);
        rafIdRef.current = null;
      }
    };
  }, [frameMeterEnabled]);

  const recordScrollBurstFrame = useCallback(() => {
    if (!import.meta.env.DEV || !frameMeterEnabled) {
      return;
    }
    lastScrollMsRef.current = performance.now();
    if (rafIdRef.current !== null) {
      return;
    }
    frameTimestampsRef.current = [];
    const tick = (ts: number) => {
      frameTimestampsRef.current.push(ts);
      if (performance.now() - lastScrollMsRef.current > 250) {
        rafIdRef.current = null;
        setFrameSummary(summariseFrames(frameTimestampsRef.current));
        return;
      }
      if (frameTimestampsRef.current.length % 10 === 0) {
        setFrameSummary(summariseFrames(frameTimestampsRef.current));
      }
      rafIdRef.current = requestAnimationFrame(tick);
    };
    rafIdRef.current = requestAnimationFrame(tick);
  }, [frameMeterEnabled]);

  const totalRows = safeTotal > 0 ? Math.ceil(safeTotal / columns) : 0;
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

  const effectiveFocusedIndex =
    safeTotal > 0 ? Math.max(0, Math.min(safeTotal - 1, focusedIndex)) : -1;
  const focusedTileRendered =
    effectiveFocusedIndex >= 0 &&
    getItemAt(effectiveFocusedIndex) !== undefined &&
    effectiveFocusedIndex >= visibleRange.firstIndex &&
    effectiveFocusedIndex <= visibleRange.lastIndex;

  useEffect(() => {
    const pending = pendingKeyboardFocusIndexRef.current;
    if (pending === null || viewerOpen) return;
    const btn = tileButtonByIndexRef.current.get(pending);
    if (btn) {
      pendingKeyboardFocusIndexRef.current = null;
      btn.focus({ preventScroll: true });
    }
  }, [reconciledWindows, visibleRange.firstIndex, visibleRange.lastIndex, viewerOpen]);

  const handleGridKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (safeTotal === 0) return;
      if (
        e.key !== "ArrowLeft" &&
        e.key !== "ArrowRight" &&
        e.key !== "ArrowUp" &&
        e.key !== "ArrowDown" &&
        e.key !== "Home" &&
        e.key !== "End"
      ) {
        return;
      }
      e.preventDefault();
      const current = effectiveFocusedIndex >= 0 ? effectiveFocusedIndex : 0;
      const targetIdx = nextIndex({
        key: e.key,
        index: current,
        columns,
        total: safeTotal,
      });
      if (targetIdx < 0 || targetIdx >= safeTotal) return;

      setFocusedIndex(targetIdx);
      pendingKeyboardFocusIndexRef.current = targetIdx;

      const el = scrollContainerRef.current;
      if (el) {
        const row = Math.floor(targetIdx / columns);
        const itemTop = row * ROW_HEIGHT;
        const itemBottom = itemTop + TILE_SIZE;
        const innerHeight = Math.max(TILE_SIZE, el.clientHeight - GRID_GAP * 2);
        const nextScrollTop = scrollTopToReveal({
          itemTop,
          itemBottom,
          scrollTop: el.scrollTop,
          viewportHeight: innerHeight,
        });
        if (nextScrollTop !== el.scrollTop) {
          el.scrollTop = nextScrollTop;
          setScrollTop(nextScrollTop);
        }
      }

      const targetBtn = tileButtonByIndexRef.current.get(targetIdx);
      if (targetBtn) {
        pendingKeyboardFocusIndexRef.current = null;
        targetBtn.focus({ preventScroll: true });
      }
    },
    [safeTotal, effectiveFocusedIndex, columns],
  );

  return (
    <section
      aria-label="Photo library"
      style={{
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
          marginBottom: "0.75rem",
        }}
      >
        <div style={{ display: "flex", alignItems: "baseline", gap: "0.75rem" }}>
          <h2 style={{ margin: 0, color: "#0f172a" }}>Photos</h2>
          <span style={{ fontSize: "0.9rem", color: "#334155" }}>
            {totalCount === null ? "…" : `${totalCount} ${totalCount === 1 ? "photo" : "photos"}`}
          </span>
        </div>
      </div>

      <SearchBar
        filters={searchFilters}
        onChange={setSearchFilters}
        disabled={!hasFilters && effectiveRoots.every((r) => r.fileCount === 0)}
        viewerOpen={viewerOpen}
        metadataDoneRevision={metadataDoneRevision}
      />

      {(() => {
        const banner = incompleteBannerText(searchFilters, bgStatus);
        if (!banner) return null;
        return (
          <div
            role="status"
            style={{
              padding: "0.55rem 0.85rem",
              marginBottom: "0.75rem",
              backgroundColor: "#eff6ff",
              border: "1px solid #bfdbfe",
              borderRadius: "6px",
              color: "#1e3a8a",
              fontSize: "0.86rem",
            }}
          >
            {banner}
          </div>
        );
      })()}

      {import.meta.env.DEV && (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "1rem",
            flexWrap: "wrap",
            padding: "0.45rem 0.75rem",
            marginBottom: "0.75rem",
            backgroundColor: "#f1f5f9",
            border: "1px solid #cbd5e1",
            borderRadius: "6px",
            fontSize: "0.82rem",
            color: "#334155",
          }}
        >
          <label style={{ display: "flex", alignItems: "center", gap: "0.4rem", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={frameMeterEnabled}
              onChange={(e) => setFrameMeterEnabled(e.target.checked)}
            />
            <span>Frame meter</span>
          </label>
          {frameMeterEnabled && (
            <span>
              Avg FPS: <strong>{frameSummary.avgFps.toFixed(1)}</strong> · Worst frame:{" "}
              <strong>{frameSummary.worstFrameMs.toFixed(1)} ms</strong> · Frames &gt; 20 ms:{" "}
              <strong>{frameSummary.longFrames}</strong> ({frameSummary.sampleCount} samples)
            </span>
          )}
          {thumbStats && (
            <span>
              Queue: req <strong>{thumbStats.requested}</strong> · started{" "}
              <strong>{thumbStats.started}</strong> · ok <strong>{thumbStats.completed}</strong> ·
              dropped <strong>{thumbStats.dropped}</strong> · fail{" "}
              <strong>{thumbStats.failed}</strong> · q{" "}
              <strong>{thumbStats.queuedNow}</strong> (max{" "}
              <strong>{thumbStats.queuedMax}</strong>)
            </span>
          )}
        </div>
      )}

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
            onClick={() => void refreshTotalAndReset(queryRequest, false)}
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

      {loadingInitial && !listError && totalCount === null && (
        <p style={{ color: "#334155", margin: "2rem 0" }}>Loading photos…</p>
      )}

      {!loadingInitial && !listError && (totalCount ?? 0) === 0 && (
        <div style={{ color: "#334155", margin: "2rem 0", display: "flex", alignItems: "center", gap: "0.75rem" }}>
          {hasFilters ? (
            <>
              <span>No photos match these filters.</span>
              <button
                type="button"
                className="pg-btn"
                onClick={() => setSearchFilters({})}
                style={{
                  padding: "0.35rem 0.75rem",
                  backgroundColor: "#ffffff",
                  border: "1px solid #cbd5e1",
                  borderRadius: "4px",
                  cursor: "pointer",
                }}
              >
                Clear filters
              </button>
            </>
          ) : (
            <span>
              {filter.kind === "all"
                ? "No photos yet. Add a folder and press Scan."
                : "No supported photos in this folder yet."}
            </span>
          )}
        </div>
      )}

      {safeTotal > 0 && (
        <div
          ref={scrollContainerRef}
          aria-label="Photo grid"
          tabIndex={focusedTileRendered ? -1 : 0}
          onKeyDown={handleGridKeyDown}
          onScroll={(e) => {
            setScrollTop(e.currentTarget.scrollTop);
            recordScrollBurstFrame();
            if (scrollStopTimerRef.current !== null) {
              clearTimeout(scrollStopTimerRef.current);
            }
            scrollStopTimerRef.current = setTimeout(() => {
              scrollStopTimerRef.current = null;
              const latest = latestWantedRef.current;
              sendWantedNow(latest.key, latest.ids);
            }, WANTED_DEBOUNCE_MS);
          }}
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
              const rowEnd = Math.min(safeTotal, rowStart + columns);
              const rowIndices: number[] = [];
              for (let idx = rowStart; idx < rowEnd; idx += 1) {
                rowIndices.push(idx);
              }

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
                  {rowIndices.map((itemIndex) => {
                    const item = getItemAt(itemIndex);
                    if (!item) {
                      return (
                        <div
                          key={`placeholder-${itemIndex}`}
                          aria-hidden="true"
                          style={{
                            width: `${TILE_SIZE}px`,
                            height: `${TILE_SIZE}px`,
                            border: "1px solid #cbd5e1",
                            borderRadius: "6px",
                            backgroundColor: "#e2e8f0",
                          }}
                        />
                      );
                    }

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
                        tabIndex={itemIndex === effectiveFocusedIndex ? 0 : -1}
                        ref={(node) => {
                          if (node) {
                            tileButtonRefs.current.set(item.assetId, node);
                            tileButtonByIndexRef.current.set(itemIndex, node);
                          } else {
                            tileButtonRefs.current.delete(item.assetId);
                            tileButtonByIndexRef.current.delete(itemIndex);
                          }
                        }}
                        className={
                          restoredFocusAssetId === item.assetId
                            ? "pg-tile-btn pg-restored-focus"
                            : "pg-tile-btn"
                        }
                        aria-label={item.name}
                        onFocus={() => setFocusedIndex(itemIndex)}
                        onClick={() => {
                          setFocusedIndex(itemIndex);
                          handleOpenViewer(itemIndex, item.assetId);
                        }}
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
          {inFlightCount > 0 && (
            <p style={{ color: "#334155", margin: "0.75rem 0", textAlign: "center" }}>
              Loading photos…
            </p>
          )}
        </div>
      )}

      {viewerIndex !== null &&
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
                  {viewerDetail?.name ?? activeViewerItem?.name ?? "Loading…"}
                </h1>
                <div style={{ fontSize: "0.85rem", color: "#cbd5e1", marginTop: "0.2rem" }}>
                  {(viewerDetail?.format ?? activeViewerItem?.format ?? "Unknown").toUpperCase()}
                  {viewerDetail && (
                    <>
                      {" · "}
                      {formatFileSize(viewerDetail.sizeBytes)}
                      {" · "}
                      {viewerDetail.details
                        ? formatDateTaken(
                            viewerDetail.details.dateTakenMs,
                            viewerDetail.details.dateTakenSource,
                          )
                        : formatModifiedDate(viewerDetail.modifiedAtMs)}
                      {viewerDetail.details && (
                        <>
                          {viewerDetail.details.width && viewerDetail.details.height
                            ? ` · ${formatDimensions(viewerDetail.details.width, viewerDetail.details.height)}`
                            : ""}
                          {(viewerDetail.details.cameraMake ||
                            viewerDetail.details.cameraModel ||
                            viewerDetail.details.lensModel) &&
                            ` · ${formatCamera(
                              viewerDetail.details.cameraMake,
                              viewerDetail.details.cameraModel,
                              viewerDetail.details.lensModel,
                            )}`}
                          {viewerDetail.details.latitude !== null &&
                            viewerDetail.details.longitude !== null &&
                            ` · ${formatCoordinates(
                              viewerDetail.details.latitude,
                              viewerDetail.details.longitude,
                            )}`}
                        </>
                      )}
                      {" · "}
                      {viewerDetail.rootName}
                    </>
                  )}
                  {viewerDetailError && ` · ${viewerDetailError}`}
                </div>
                {viewerDetail?.details?.caption && (
                  <div style={{ fontSize: "0.8rem", color: "#e2e8f0", marginTop: "0.2rem" }}>
                    {viewerDetail.details.caption}
                  </div>
                )}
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
                  disabled={viewerIndex >= safeTotal - 1}
                  onClick={() =>
                    setViewerIndex((prev) =>
                      prev !== null && prev < safeTotal - 1 ? prev + 1 : prev,
                    )
                  }
                  style={{
                    padding: "0.4rem 0.8rem",
                    backgroundColor: "#1e293b",
                    color: viewerIndex >= safeTotal - 1 ? "#64748b" : "#f8fafc",
                    border: "1px solid #475569",
                    borderRadius: "4px",
                    cursor: viewerIndex >= safeTotal - 1 ? "not-allowed" : "pointer",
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
              {!activeViewerItem ? (
                <p style={{ fontSize: "1rem", color: "#cbd5e1" }}>Loading photo…</p>
              ) : activeViewerItem.hasError || (activeViewerItem.available && viewerPreviewFailed) ? (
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
