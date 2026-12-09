export interface FlatFolderNode {
  folderId: string;
  parentId: string | null;
  name: string;
  assetCount: number;
  subtreeCount: number;
}

export interface TreeFolderNode extends FlatFolderNode {
  children: TreeFolderNode[];
}

export interface VisibleFolderRow {
  id: string;
  parentId: string | null;
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
  node: TreeFolderNode;
}

export interface TreeKeyRow {
  id: string;
  parentId: string | null;
  hasChildren: boolean;
  expanded: boolean;
}

export interface TreeKeyResult {
  nextIndex: number;
  toggleExpandId?: string;
  selectId?: string;
  handled: boolean;
}

/**
 * Builds a forest of folder nodes from flat rows returned by `list_folders`.
 * Any folder whose `parentId` is absent or refers to itself is promoted to top level.
 */
export function buildTree(flat: readonly FlatFolderNode[]): TreeFolderNode[] {
  const byId = new Map<string, TreeFolderNode>();
  const ordered: TreeFolderNode[] = [];

  for (const item of flat) {
    if (byId.has(item.folderId)) {
      continue;
    }
    const node: TreeFolderNode = {
      folderId: item.folderId,
      parentId: item.parentId,
      name: item.name,
      assetCount: item.assetCount,
      subtreeCount: item.subtreeCount,
      children: [],
    };
    byId.set(item.folderId, node);
    ordered.push(node);
  }

  const roots: TreeFolderNode[] = [];
  for (const node of ordered) {
    if (
      node.parentId !== null &&
      node.parentId !== node.folderId &&
      byId.has(node.parentId)
    ) {
      const parent = byId.get(node.parentId);
      if (parent) {
        parent.children.push(node);
      }
    } else {
      roots.push(node);
    }
  }

  return roots;
}

/**
 * Produces the flattened list of currently visible folder rows in tree order.
 * Iterative DFS handles deeply nested trees without recursion limits.
 */
export function visibleRows(
  tree: readonly TreeFolderNode[],
  expanded: ReadonlySet<string>,
): VisibleFolderRow[] {
  const rows: VisibleFolderRow[] = [];
  const stack: Array<{
    node: TreeFolderNode;
    depth: number;
    effectiveParentId: string | null;
  }> = [];
  const visited = new Set<string>();

  for (let i = tree.length - 1; i >= 0; i--) {
    stack.push({ node: tree[i], depth: 0, effectiveParentId: null });
  }

  while (stack.length > 0) {
    const entry = stack.pop();
    if (!entry) {
      continue;
    }
    const { node, depth, effectiveParentId } = entry;
    if (visited.has(node.folderId)) {
      continue;
    }
    visited.add(node.folderId);

    const hasChildren = node.children.length > 0;
    const isExpanded = hasChildren && expanded.has(node.folderId);

    rows.push({
      id: node.folderId,
      parentId: effectiveParentId,
      depth,
      hasChildren,
      expanded: isExpanded,
      node,
    });

    if (isExpanded) {
      for (let i = node.children.length - 1; i >= 0; i--) {
        stack.push({
          node: node.children[i],
          depth: depth + 1,
          effectiveParentId: node.folderId,
        });
      }
    }
  }

  return rows;
}

/**
 * Pure ARIA tree keyboard handler.
 */
export function treeKey({
  key,
  rows,
  index,
  expanded,
}: {
  key: string;
  rows: readonly TreeKeyRow[];
  index: number;
  expanded?: ReadonlySet<string>;
}): TreeKeyResult {
  if (rows.length === 0) {
    return { nextIndex: -1, handled: false };
  }
  const safeIndex = Math.max(0, Math.min(rows.length - 1, Math.trunc(index)));
  const current = rows[safeIndex];
  const isExpanded =
    current.hasChildren &&
    (expanded ? expanded.has(current.id) : current.expanded);

  switch (key) {
    case "ArrowDown":
      return {
        nextIndex: Math.min(rows.length - 1, safeIndex + 1),
        handled: true,
      };
    case "ArrowUp":
      return {
        nextIndex: Math.max(0, safeIndex - 1),
        handled: true,
      };
    case "Home":
      return { nextIndex: 0, handled: true };
    case "End":
      return { nextIndex: rows.length - 1, handled: true };
    case "ArrowRight": {
      if (current.hasChildren && !isExpanded) {
        return {
          nextIndex: safeIndex,
          toggleExpandId: current.id,
          handled: true,
        };
      }
      if (
        current.hasChildren &&
        isExpanded &&
        safeIndex + 1 < rows.length &&
        rows[safeIndex + 1].parentId === current.id
      ) {
        return { nextIndex: safeIndex + 1, handled: true };
      }
      return { nextIndex: safeIndex, handled: true };
    }
    case "ArrowLeft": {
      if (current.hasChildren && isExpanded) {
        return {
          nextIndex: safeIndex,
          toggleExpandId: current.id,
          handled: true,
        };
      }
      if (current.parentId !== null) {
        const parentIndex = rows.findIndex((row) => row.id === current.parentId);
        if (parentIndex >= 0) {
          return { nextIndex: parentIndex, handled: true };
        }
      }
      return { nextIndex: safeIndex, handled: true };
    }
    case "Enter":
      return {
        nextIndex: safeIndex,
        selectId: current.id,
        handled: true,
      };
    default:
      return { nextIndex: safeIndex, handled: false };
  }
}
