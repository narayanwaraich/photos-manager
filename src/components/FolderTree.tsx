import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  countAssets,
  listFolders,
  type FolderTreeNode,
  type RootSummary,
} from "../lib/tauri";
import { buildTree, treeKey, visibleRows, type TreeKeyRow } from "../lib/folderTree";

export type LibrarySelection =
  | { kind: "all" }
  | { kind: "root"; rootId: string }
  | { kind: "folder"; rootId: string; folderId: string };

interface FolderTreeProps {
  roots: RootSummary[];
  selection: LibrarySelection;
  onSelect: (next: LibrarySelection) => void;
  refreshSignal: number;
}

const TREE_STYLES = `
.ft-tree {
  outline: none;
}
.ft-row {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.35rem 0.5rem;
  border-radius: 5px;
  cursor: pointer;
  user-select: none;
  font-size: 0.88rem;
  color: #0f172a;
}
.ft-row:hover {
  background-color: #f1f5f9;
}
.ft-row[aria-selected="true"] {
  background-color: #dbeafe;
  color: #1e3a8a;
  font-weight: 600;
}
.ft-row:focus-visible {
  outline: 2px solid #2563eb;
  outline-offset: -2px;
}
.ft-chevron {
  width: 1.25rem;
  height: 1.25rem;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: none;
  background: transparent;
  padding: 0;
  cursor: pointer;
  color: #475569;
  flex-shrink: 0;
  font-size: 0.72rem;
}
`;

interface UnifiedTreeRow extends TreeKeyRow {
  depth: number;
  selection: LibrarySelection;
  label: string;
  countText: string | null;
  offlineNote: string | null;
  kind: "all" | "root" | "folder";
  rootId?: string;
  folderId?: string;
}

export function selectionMatches(a: LibrarySelection, b: LibrarySelection): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "all") return true;
  if (a.kind === "root" && b.kind === "root") return a.rootId === b.rootId;
  if (a.kind === "folder" && b.kind === "folder") {
    return a.rootId === b.rootId && a.folderId === b.folderId;
  }
  return false;
}

export function FolderTree({
  roots,
  selection,
  onSelect,
  refreshSignal,
}: FolderTreeProps) {
  const [allCount, setAllCount] = useState<number>(0);
  const [expandedRoots, setExpandedRoots] = useState<Set<string>>(() => new Set());
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(() => new Set());
  const [foldersByRoot, setFoldersByRoot] = useState<Record<string, FolderTreeNode[]>>({});
  const [loadingRoots, setLoadingRoots] = useState<Record<string, boolean>>({});
  const [errorByRoot, setErrorByRoot] = useState<Record<string, string>>({});
  const [focusedRowId, setFocusedRowId] = useState<string>("__all__");

  const rowRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const foldersByRootRef = useRef<Record<string, FolderTreeNode[]>>({});
  foldersByRootRef.current = foldersByRoot;
  const expandedRootsRef = useRef<Set<string>>(expandedRoots);
  expandedRootsRef.current = expandedRoots;

  const selectionRef = useRef<LibrarySelection>(selection);
  selectionRef.current = selection;

  // Refresh the "All photos" count whenever roots or refreshSignal change.
  useEffect(() => {
    let cancelled = false;
    if (roots.length === 0) {
      setAllCount(0);
      return;
    }
    void countAssets({}).then((res) => {
      if (cancelled) return;
      if (res.status === "ok") {
        setAllCount(res.data);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [roots, refreshSignal]);

  const fetchRootFolders = useCallback(async (rootId: string, force: boolean) => {
    if (!force && Object.prototype.hasOwnProperty.call(foldersByRootRef.current, rootId)) {
      return;
    }
    setLoadingRoots((prev) => ({ ...prev, [rootId]: true }));
    setErrorByRoot((prev) => {
      if (!(rootId in prev)) return prev;
      const next = { ...prev };
      delete next[rootId];
      return next;
    });

    const res = await listFolders(rootId);
    setLoadingRoots((prev) => ({ ...prev, [rootId]: false }));

    if (res.status === "ok") {
      setFoldersByRoot((prev) => ({ ...prev, [rootId]: res.data }));
      const sel = selectionRef.current;
      if (
        sel.kind === "folder" &&
        sel.rootId === rootId &&
        !res.data.some((node) => node.folderId === sel.folderId)
      ) {
        onSelect({ kind: "root", rootId });
      }
    } else {
      setErrorByRoot((prev) => ({
        ...prev,
        [rootId]: "Could not load folders.",
      }));
    }
  }, [onSelect]);

  // Invalidate cached folder trees on refreshSignal change and re-fetch open roots.
  const prevRefreshRef = useRef<number>(refreshSignal);
  useEffect(() => {
    if (prevRefreshRef.current === refreshSignal) {
      return;
    }
    prevRefreshRef.current = refreshSignal;
    setFoldersByRoot({});
    setErrorByRoot({});
    for (const rootId of expandedRootsRef.current) {
      void fetchRootFolders(rootId, true);
    }
  }, [refreshSignal, fetchRootFolders]);

  // Fall back to "All photos" if the selected root was removed.
  useEffect(() => {
    if (selection.kind === "all") return;
    if (!roots.some((r) => r.id === selection.rootId)) {
      onSelect({ kind: "all" });
    }
  }, [roots, selection, onSelect]);

  const toggleRootExpand = useCallback(
    (root: RootSummary) => {
      const willExpand = !expandedRootsRef.current.has(root.id);
      setExpandedRoots((prev) => {
        const next = new Set(prev);
        if (willExpand) {
          next.add(root.id);
        } else {
          next.delete(root.id);
        }
        return next;
      });
      if (willExpand && root.lastScanAtMs !== null) {
        void fetchRootFolders(root.id, false);
      }
    },
    [fetchRootFolders],
  );

  const toggleFolderExpand = useCallback((folderId: string) => {
    setExpandedFolders((prev) => {
      const next = new Set(prev);
      if (next.has(folderId)) {
        next.delete(folderId);
      } else {
        next.add(folderId);
      }
      return next;
    });
  }, []);

  const unifiedRows = useMemo<UnifiedTreeRow[]>(() => {
    const out: UnifiedTreeRow[] = [
      {
        id: "__all__",
        parentId: null,
        hasChildren: false,
        expanded: false,
        depth: 0,
        selection: { kind: "all" },
        label: "All photos",
        countText: `(${allCount})`,
        offlineNote: null,
        kind: "all",
      },
    ];

    for (const root of roots) {
      const isExpanded = expandedRoots.has(root.id);
      const cached = foldersByRoot[root.id];
      const rootCount = cached
        ? cached
            .filter((node) => node.parentId === null)
            .reduce((acc, node) => acc + node.subtreeCount, 0)
        : null;

      out.push({
        id: `root:${root.id}`,
        parentId: null,
        hasChildren: true,
        expanded: isExpanded,
        depth: 0,
        selection: { kind: "root", rootId: root.id },
        label: root.label,
        countText: rootCount !== null ? `(${rootCount})` : null,
        offlineNote:
          root.status === "Offline"
            ? "Not available while the folder is offline"
            : null,
        kind: "root",
        rootId: root.id,
      });

      if (isExpanded && cached && cached.length > 0) {
        const tree = buildTree(cached);
        const visible = visibleRows(tree, expandedFolders);
        for (const fRow of visible) {
          out.push({
            id: `folder:${root.id}:${fRow.id}`,
            parentId:
              fRow.parentId !== null
                ? `folder:${root.id}:${fRow.parentId}`
                : `root:${root.id}`,
            hasChildren: fRow.hasChildren,
            expanded: fRow.expanded,
            depth: 1 + fRow.depth,
            selection: { kind: "folder", rootId: root.id, folderId: fRow.id },
            label: fRow.node.name,
            countText: `(${fRow.node.subtreeCount})`,
            offlineNote: null,
            kind: "folder",
            rootId: root.id,
            folderId: fRow.id,
          });
        }
      }
    }

    return out;
  }, [allCount, roots, expandedRoots, expandedFolders, foldersByRoot]);

  const effectiveFocusedId = unifiedRows.some((r) => r.id === focusedRowId)
    ? focusedRowId
    : "__all__";

  const focusRowById = useCallback((rowId: string) => {
    setFocusedRowId(rowId);
    const el = rowRefs.current.get(rowId);
    if (el) {
      el.focus();
    }
  }, []);

  const handleTreeKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      const idx = unifiedRows.findIndex((r) => r.id === effectiveFocusedId);
      if (idx === -1) return;

      const result = treeKey({
        key: e.key,
        rows: unifiedRows,
        index: idx,
      });
      if (!result.handled) return;

      e.preventDefault();
      if (result.nextIndex !== idx && unifiedRows[result.nextIndex]) {
        focusRowById(unifiedRows[result.nextIndex].id);
      }
      if (result.toggleExpandId) {
        const target = unifiedRows.find((r) => r.id === result.toggleExpandId);
        if (target?.kind === "root" && target.rootId) {
          const root = roots.find((r) => r.id === target.rootId);
          if (root) toggleRootExpand(root);
        } else if (target?.kind === "folder" && target.folderId) {
          toggleFolderExpand(target.folderId);
        }
      }
      if (result.selectId) {
        const target = unifiedRows.find((r) => r.id === result.selectId);
        if (target) {
          onSelect(target.selection);
        }
      }
    },
    [
      unifiedRows,
      effectiveFocusedId,
      focusRowById,
      roots,
      toggleRootExpand,
      toggleFolderExpand,
      onSelect,
    ],
  );

  return (
    <aside
      aria-label="Folder sidebar"
      style={{
        width: "260px",
        flexShrink: 0,
        border: "1px solid #cbd5e1",
        borderRadius: "8px",
        padding: "0.75rem",
        backgroundColor: "#ffffff",
        maxHeight: "72vh",
        overflowY: "auto",
      }}
    >
      <style>{TREE_STYLES}</style>
      <h2 style={{ margin: "0 0 0.5rem 0", fontSize: "1rem", color: "#0f172a" }}>
        Folders
      </h2>

      <div
        role="tree"
        aria-label="Folders"
        className="ft-tree"
        onKeyDown={handleTreeKeyDown}
      >
        {unifiedRows.map((row) => {
          const isSelected = selectionMatches(selection, row.selection);
          const isFocused = row.id === effectiveFocusedId;
          const rootObj =
            row.kind === "root" && row.rootId
              ? roots.find((r) => r.id === row.rootId)
              : undefined;
          const isOffline = row.offlineNote !== null;
          const isLoading =
            row.kind === "root" && row.rootId ? Boolean(loadingRoots[row.rootId]) : false;
          const rootError =
            row.kind === "root" && row.rootId ? errorByRoot[row.rootId] : undefined;
          const cachedFolders =
            row.kind === "root" && row.rootId ? foldersByRoot[row.rootId] : undefined;
          const showEmptyScanned =
            row.kind === "root" &&
            row.expanded &&
            rootObj &&
            !isLoading &&
            !rootError &&
            (rootObj.lastScanAtMs === null ||
              (cachedFolders !== undefined && cachedFolders.length === 0));

          return (
            <div key={row.id}>
              <div
                ref={(el) => {
                  if (el) {
                    rowRefs.current.set(row.id, el);
                  } else {
                    rowRefs.current.delete(row.id);
                  }
                }}
                role="treeitem"
                aria-level={row.depth + 1}
                aria-selected={isSelected}
                aria-expanded={row.hasChildren ? row.expanded : undefined}
                tabIndex={isFocused ? 0 : -1}
                className="ft-row"
                style={{
                  paddingLeft: `${0.4 + row.depth * 1.1}rem`,
                  color: isOffline ? "#64748b" : undefined,
                }}
                onClick={() => {
                  setFocusedRowId(row.id);
                  onSelect(row.selection);
                }}
              >
                {row.hasChildren ? (
                  <button
                    type="button"
                    aria-label={row.expanded ? `Collapse ${row.label}` : `Expand ${row.label}`}
                    tabIndex={-1}
                    className="ft-chevron"
                    onClick={(e) => {
                      e.stopPropagation();
                      setFocusedRowId(row.id);
                      if (row.kind === "root" && rootObj) {
                        toggleRootExpand(rootObj);
                      } else if (row.kind === "folder" && row.folderId) {
                        toggleFolderExpand(row.folderId);
                      }
                    }}
                  >
                    {row.expanded ? "▾" : "▸"}
                  </button>
                ) : (
                  <span style={{ width: "1.25rem", flexShrink: 0 }} aria-hidden="true" />
                )}
                <span
                  style={{
                    flex: 1,
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                  title={row.label}
                >
                  {row.label}
                </span>
                {row.countText && (
                  <span style={{ fontSize: "0.78rem", color: "#64748b", flexShrink: 0 }}>
                    {row.countText}
                  </span>
                )}
              </div>

              {row.offlineNote && (
                <div
                  style={{
                    paddingLeft: `${1.8 + row.depth * 1.1}rem`,
                    paddingBottom: "0.25rem",
                    fontSize: "0.76rem",
                    color: "#64748b",
                  }}
                >
                  {row.offlineNote}
                </div>
              )}

              {row.kind === "root" && row.expanded && isLoading && (
                <div
                  style={{
                    padding: "0.25rem 0.5rem 0.25rem 2.2rem",
                    fontSize: "0.8rem",
                    color: "#64748b",
                  }}
                >
                  Loading folders…
                </div>
              )}

              {row.kind === "root" && row.expanded && rootError && row.rootId && (
                <div
                  role="alert"
                  style={{
                    padding: "0.25rem 0.5rem 0.25rem 2.2rem",
                    fontSize: "0.8rem",
                    color: "#991b1b",
                    display: "flex",
                    alignItems: "center",
                    gap: "0.5rem",
                  }}
                >
                  <span>{rootError}</span>
                  <button
                    type="button"
                    onClick={() => {
                      if (row.rootId) void fetchRootFolders(row.rootId, true);
                    }}
                    style={{
                      padding: "0.15rem 0.45rem",
                      fontSize: "0.75rem",
                      border: "1px solid #fecaca",
                      borderRadius: "4px",
                      backgroundColor: "#ffffff",
                      color: "#991b1b",
                      cursor: "pointer",
                    }}
                  >
                    Retry
                  </button>
                </div>
              )}

              {showEmptyScanned && (
                <div
                  style={{
                    padding: "0.25rem 0.5rem 0.25rem 2.2rem",
                    fontSize: "0.8rem",
                    color: "#64748b",
                  }}
                >
                  {rootObj?.lastScanAtMs === null
                    ? "No folders yet. Press Scan."
                    : "No subfolders."}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </aside>
  );
}
