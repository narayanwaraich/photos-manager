export type SizePreset = "under1mb" | "1to10mb" | "over10mb" | "over50mb";
export type MegapixelPreset = 2 | 8 | 12 | 24;
export type OrientationValue = "landscape" | "portrait" | "square";

export interface SearchFilters {
  text?: string;
  dateFrom?: string;
  dateTo?: string;
  sizePreset?: SizePreset;
  megapixelsMin?: MegapixelPreset;
  orientation?: OrientationValue;
  camera?: string;
  lens?: string;
  hasLocation?: boolean;
  favouriteOnly?: boolean;
}

export interface LibraryScope {
  kind: "all" | "root" | "folder";
  rootId?: string;
  folderId?: string;
}

export type FilterChipKey =
  | "text"
  | "dateFrom"
  | "dateTo"
  | "sizePreset"
  | "megapixelsMin"
  | "orientation"
  | "camera"
  | "lens"
  | "hasLocation"
  | "favouriteOnly";

export interface FilterChip {
  key: FilterChipKey;
  label: string;
}

export interface AssetQueryPayload {
  rootId?: string;
  folderId?: string;
  text?: string;
  dateFrom?: number;
  dateTo?: number;
  sizeMin?: number;
  sizeMax?: number;
  minWidth?: number;
  minHeight?: number;
  orientation?: OrientationValue;
  camera?: string;
  lens?: string;
  hasLocation?: boolean;
  favouriteOnly?: boolean;
}

export interface AssetFilterRequestPayload {
  rootId?: string;
  folderId?: string;
  filters?: AssetQueryPayload;
}

export interface MetadataProgressStatus {
  metadata: {
    done: number;
    total: number;
  };
}

const SIZE_PRESET_BOUNDS: Record<
  SizePreset,
  { label: string; sizeMin?: number; sizeMax?: number }
> = {
  under1mb: { label: "Under 1 MB", sizeMax: 1_000_000 - 1 },
  "1to10mb": { label: "1 to 10 MB", sizeMin: 1_000_000, sizeMax: 10_000_000 },
  over10mb: { label: "Over 10 MB", sizeMin: 10_000_000 },
  over50mb: { label: "Over 50 MB", sizeMin: 50_000_000 },
};

const MEGAPIXEL_MIN_SIDE: Record<MegapixelPreset, number> = {
  2: 1080,
  8: 2160,
  12: 3000,
  24: 4000,
};

function parseYmd(raw: string | undefined): { y: number; m: number; d: number } | null {
  if (!raw) return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(raw.trim());
  if (!match) return null;
  const y = Number(match[1]);
  const m = Number(match[2]);
  const d = Number(match[3]);
  if (m < 1 || m > 12 || d < 1 || d > 31) return null;
  return { y, m, d };
}

/**
 * Converts `YYYY-MM-DD` date-picker strings into inclusive wall-clock UTC day bounds (D58).
 */
export function dateInputToUtcBounds(
  dateFrom?: string,
  dateTo?: string,
): { dateFrom?: number; dateTo?: number } {
  const fromParts = parseYmd(dateFrom);
  const toParts = parseYmd(dateTo);
  return {
    dateFrom: fromParts ? Date.UTC(fromParts.y, fromParts.m - 1, fromParts.d, 0, 0, 0, 0) : undefined,
    dateTo: toParts ? Date.UTC(toParts.y, toParts.m - 1, toParts.d, 23, 59, 59, 999) : undefined,
  };
}

export function hasAnySearchFilter(filters: SearchFilters): boolean {
  return chipsFromFilters(filters).length > 0;
}

export function hasActiveDetailFilter(filters: SearchFilters): boolean {
  return Boolean(
    filters.text?.trim() ||
      filters.dateFrom ||
      filters.dateTo ||
      filters.megapixelsMin ||
      filters.orientation ||
      filters.camera ||
      filters.lens ||
      filters.hasLocation,
  );
}

export function chipsFromFilters(filters: SearchFilters): FilterChip[] {
  const chips: FilterChip[] = [];
  const trimmedText = filters.text?.trim();
  if (trimmedText) {
    chips.push({ key: "text", label: `Text: ${trimmedText}` });
  }
  if (filters.dateFrom) {
    chips.push({ key: "dateFrom", label: `From: ${filters.dateFrom}` });
  }
  if (filters.dateTo) {
    chips.push({ key: "dateTo", label: `To: ${filters.dateTo}` });
  }
  if (filters.sizePreset) {
    chips.push({
      key: "sizePreset",
      label: `Size: ${SIZE_PRESET_BOUNDS[filters.sizePreset].label}`,
    });
  }
  if (filters.megapixelsMin) {
    chips.push({
      key: "megapixelsMin",
      label: `At least ${filters.megapixelsMin} MP`,
    });
  }
  if (filters.orientation) {
    const cap = filters.orientation[0].toUpperCase() + filters.orientation.slice(1);
    chips.push({ key: "orientation", label: `Orientation: ${cap}` });
  }
  if (filters.camera) {
    chips.push({ key: "camera", label: `Camera: ${filters.camera}` });
  }
  if (filters.lens) {
    chips.push({ key: "lens", label: `Lens: ${filters.lens}` });
  }
  if (filters.hasLocation) {
    chips.push({ key: "hasLocation", label: "Has location" });
  }
  if (filters.favouriteOnly) {
    chips.push({ key: "favouriteOnly", label: "Favourites only" });
  }
  return chips;
}

export function removeChip(filters: SearchFilters, key: FilterChipKey): SearchFilters {
  const next: SearchFilters = { ...filters };
  delete next[key];
  return next;
}

export function filtersToRequest(
  scope: LibraryScope,
  filters: SearchFilters,
): AssetFilterRequestPayload {
  const rootId = scope.kind === "root" ? scope.rootId : undefined;
  const folderId = scope.kind === "folder" ? scope.folderId : undefined;
  const bounds = dateInputToUtcBounds(filters.dateFrom, filters.dateTo);
  const sizeBounds = filters.sizePreset ? SIZE_PRESET_BOUNDS[filters.sizePreset] : undefined;
  const minSide = filters.megapixelsMin ? MEGAPIXEL_MIN_SIDE[filters.megapixelsMin] : undefined;
  const trimmedText = filters.text?.trim() || undefined;

  const query: AssetQueryPayload = {
    ...(rootId ? { rootId } : {}),
    ...(folderId ? { folderId } : {}),
    ...(trimmedText ? { text: trimmedText } : {}),
    ...(bounds.dateFrom !== undefined ? { dateFrom: bounds.dateFrom } : {}),
    ...(bounds.dateTo !== undefined ? { dateTo: bounds.dateTo } : {}),
    ...(sizeBounds?.sizeMin !== undefined ? { sizeMin: sizeBounds.sizeMin } : {}),
    ...(sizeBounds?.sizeMax !== undefined ? { sizeMax: sizeBounds.sizeMax } : {}),
    ...(minSide !== undefined ? { minWidth: minSide, minHeight: minSide } : {}),
    ...(filters.orientation ? { orientation: filters.orientation } : {}),
    ...(filters.camera ? { camera: filters.camera } : {}),
    ...(filters.lens ? { lens: filters.lens } : {}),
    ...(filters.hasLocation ? { hasLocation: true } : {}),
    ...(filters.favouriteOnly ? { favouriteOnly: true } : {}),
  };

  const hasFilters = hasAnySearchFilter(filters);
  return {
    ...(rootId ? { rootId } : {}),
    ...(folderId ? { folderId } : {}),
    ...(hasFilters ? { filters: query } : {}),
  };
}

export function listIdentityKey(scope: LibraryScope, filters: SearchFilters): string {
  const req = filtersToRequest(scope, filters);
  const scopePart =
    scope.kind === "all"
      ? "all"
      : scope.kind === "root"
        ? `root:${scope.rootId ?? ""}`
        : `folder:${scope.folderId ?? ""}`;
  return JSON.stringify([scopePart, req.filters ?? null]);
}

export function incompleteBannerText(
  filters: SearchFilters,
  status: MetadataProgressStatus | null,
): string | null {
  if (!status || status.metadata.total <= 0) {
    return null;
  }
  if (status.metadata.done >= status.metadata.total) {
    return null;
  }
  if (!hasActiveDetailFilter(filters)) {
    return null;
  }
  const doneStr = status.metadata.done.toLocaleString("en-US");
  const totalStr = status.metadata.total.toLocaleString("en-US");
  return `Photo details are still being prepared (${doneStr} of ${totalStr} done), so these results may be incomplete.`;
}
