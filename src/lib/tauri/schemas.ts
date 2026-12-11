import { z } from "zod";
import { KNOWN_IPC_ERROR_CODES } from "./errorCodes";

export const AppInfoSchema = z.object({
  appVersion: z.string(),
  platformEncoding: z.string(),
  migrationsApplied: z.number().int().nonnegative(),
});

export type AppInfoDto = z.infer<typeof AppInfoSchema>;

export const IpcErrorSchema = z.object({
  code: z.enum(KNOWN_IPC_ERROR_CODES).or(z.string()),
  message: z.string(),
});

export type IpcError = z.infer<typeof IpcErrorSchema>;

export type CommandResult<T> =
  | { status: "ok"; data: T }
  | { status: "error"; error: IpcError };

export const VolumeKindSchema = z.enum([
  "Internal",
  "Removable",
  "Network",
  "Unknown",
]);

export type VolumeKind = z.infer<typeof VolumeKindSchema>;

export const RootStatusSchema = z.enum([
  "Active",
  "Paused",
  "Offline",
  "Removed",
]);

export type RootStatus = z.infer<typeof RootStatusSchema>;

export const WatchingStateSchema = z.enum(["on", "off", "degraded"]);

export type WatchingState = z.infer<typeof WatchingStateSchema>;

export const LastJobSummarySchema = z.object({
  jobId: z.string(),
  status: z.string(),
  errorCode: z.string().nullable(),
  finishedAtMs: z.number().int().nullable(),
  trigger: z.enum(["manual", "auto"]),
});

export type LastJobSummary = z.infer<typeof LastJobSummarySchema>;

export const RootSummarySchema = z.object({
  id: z.string(),
  label: z.string(),
  pathDisplay: z.string(),
  volumeKind: VolumeKindSchema,
  volumeLabel: z.string().nullable(),
  volumeCaseSensitive: z.boolean(),
  status: RootStatusSchema,
  reachable: z.boolean(),
  fileCount: z.number().int(),
  folderCount: z.number().int(),
  lastScanAtMs: z.number().int().nullable(),
  lastJob: LastJobSummarySchema.nullable(),
  activeJobId: z.string().nullable(),
  changesDetected: z.boolean(),
  watching: WatchingStateSchema,
});

export type RootSummary = z.infer<typeof RootSummarySchema>;

export const StartScanResultSchema = z.object({
  jobId: z.string(),
});

export type StartScanResult = z.infer<typeof StartScanResultSchema>;

export const ScanCountsSchema = z.object({
  foldersSeen: z.number().int().nonnegative(),
  filesSeen: z.number().int().nonnegative(),
  new: z.number().int().nonnegative(),
  changed: z.number().int().nonnegative(),
  unchanged: z.number().int().nonnegative(),
  moved: z.number().int().nonnegative(),
  markedMissing: z.number().int().nonnegative(),
  markedInaccessible: z.number().int().nonnegative(),
  unsupported: z.number().int().nonnegative(),
  skippedByRule: z.number().int().nonnegative(),
});

export type ScanCounts = z.infer<typeof ScanCountsSchema>;

export const ScanWarningSchema = z.object({
  code: z.string(),
  relPath: z.string(),
});

export type ScanWarning = z.infer<typeof ScanWarningSchema>;

export const ScanEventSchema = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("started"),
    jobId: z.string(),
    rootId: z.string(),
  }),
  z.object({
    kind: z.literal("progress"),
    jobId: z.string(),
    foldersSeen: z.number().int().nonnegative(),
    filesSeen: z.number().int().nonnegative(),
    batches: z.number().int().nonnegative(),
  }),
  z.object({
    kind: z.literal("finished"),
    jobId: z.string(),
    outcome: z.enum(["completed", "cancelled"]),
    counts: ScanCountsSchema,
    warningCount: z.number().int().nonnegative(),
    warnings: z.array(ScanWarningSchema),
    elapsedMs: z.number().int().nonnegative(),
    recorded: z.boolean(),
  }),
  z.object({
    kind: z.literal("failed"),
    jobId: z.string(),
    code: z.string(),
    recorded: z.boolean(),
  }),
]);

export type ScanEvent = z.infer<typeof ScanEventSchema>;

export const AddRootResultSchema = z.object({
  outcome: z.enum(["added", "cancelled"]),
  rootId: z.string().optional(),
  warnings: z.array(z.string()),
});

export type AddRootResult = z.infer<typeof AddRootResultSchema>;

export const RelocateRootResultSchema = z.object({
  outcome: z.enum(["relocated", "cancelled"]),
  root: RootSummarySchema.optional(),
});

export type RelocateRootResult = z.infer<typeof RelocateRootResultSchema>;

export const RemoveRootPreviewSchema = z.object({
  rootId: z.string(),
  fileCount: z.number().int(),
  folderCount: z.number().int(),
  assetCount: z.number().int(),
});

export type RemoveRootPreview = z.infer<typeof RemoveRootPreviewSchema>;

export const AssetQuerySchema = z.object({
  rootId: z.string().optional(),
  folderId: z.string().optional(),
  text: z.string().optional(),
  dateFrom: z.number().int().optional(),
  dateTo: z.number().int().optional(),
  sizeMin: z.number().int().nonnegative().optional(),
  sizeMax: z.number().int().nonnegative().optional(),
  minWidth: z.number().int().nonnegative().optional(),
  minHeight: z.number().int().nonnegative().optional(),
  orientation: z.enum(["landscape", "portrait", "square"]).optional(),
  camera: z.string().optional(),
  lens: z.string().optional(),
  hasLocation: z.boolean().optional(),
  favouriteOnly: z.boolean().optional(),
});

export type AssetQuery = z.infer<typeof AssetQuerySchema>;

export const AssetFilterSchema = z.object({
  rootId: z.string().optional(),
  folderId: z.string().optional(),
  filters: AssetQuerySchema.optional(),
});

export type AssetFilter = z.infer<typeof AssetFilterSchema>;

export const ListAssetsRequestSchema = z.object({
  rootId: z.string().optional(),
  folderId: z.string().optional(),
  filters: AssetQuerySchema.optional(),
  cursor: z.string().optional(),
  offset: z.number().int().nonnegative().optional(),
  limit: z.number().int().positive().optional(),
});

export type ListAssetsRequest = z.infer<typeof ListAssetsRequestSchema>;

export const AssetListItemSchema = z.object({
  assetId: z.string(),
  rootId: z.string(),
  name: z.string(),
  format: z.string().nullable(),
  available: z.boolean(),
  hasError: z.boolean(),
  version: z.number().int(),
});

export type AssetListItem = z.infer<typeof AssetListItemSchema>;

export const ListAssetsResponseSchema = z.object({
  items: z.array(AssetListItemSchema),
  nextCursor: z.string().nullable(),
});

export type ListAssetsResponse = z.infer<typeof ListAssetsResponseSchema>;

export const AssetCuratedDetailsSchema = z.object({
  width: z.number().int().nullable(),
  height: z.number().int().nullable(),
  orientation: z.number().int().nullable(),
  dateTakenMs: z.number().int().nullable(),
  dateTakenSource: z.string().nullable(),
  tzOffsetMin: z.number().int().nullable(),
  cameraMake: z.string().nullable(),
  cameraModel: z.string().nullable(),
  lensModel: z.string().nullable(),
  iso: z.number().int().nullable(),
  aperture: z.number().nullable(),
  shutterSpeed: z.string().nullable(),
  focalLength: z.number().nullable(),
  latitude: z.number().nullable(),
  longitude: z.number().nullable(),
  caption: z.string().nullable(),
  extractionStatus: z.string().nullable(),
  errorCode: z.string().nullable(),
  isFavorite: z.boolean(),
});

export type AssetCuratedDetails = z.infer<typeof AssetCuratedDetailsSchema>;

export const AssetDetailSchema = z.object({
  assetId: z.string(),
  name: z.string(),
  format: z.string().nullable(),
  sizeBytes: z.number().int().nonnegative(),
  modifiedAtMs: z.number().int(),
  rootName: z.string(),
  available: z.boolean(),
  hasError: z.boolean(),
  version: z.number().int(),
  details: AssetCuratedDetailsSchema.optional(),
});

export type AssetDetail = z.infer<typeof AssetDetailSchema>;

export const AssetDetailsSchema = z.object({
  assetId: z.string(),
  name: z.string(),
  format: z.string().nullable(),
  sizeBytes: z.number().int().nonnegative(),
  modifiedAtMs: z.number().int(),
  rootName: z.string(),
  available: z.boolean(),
  hasError: z.boolean(),
  version: z.number().int(),
  width: z.number().int().nullable(),
  height: z.number().int().nullable(),
  orientation: z.number().int().nullable(),
  dateTakenMs: z.number().int().nullable(),
  dateTakenSource: z.string().nullable(),
  tzOffsetMin: z.number().int().nullable(),
  cameraMake: z.string().nullable(),
  cameraModel: z.string().nullable(),
  lensModel: z.string().nullable(),
  iso: z.number().int().nullable(),
  aperture: z.number().nullable(),
  shutterSpeed: z.string().nullable(),
  focalLength: z.number().nullable(),
  latitude: z.number().nullable(),
  longitude: z.number().nullable(),
  caption: z.string().nullable(),
  extractionStatus: z.string().nullable(),
  errorCode: z.string().nullable(),
  isFavorite: z.boolean(),
});

export type AssetDetails = z.infer<typeof AssetDetailsSchema>;

export const BackgroundStatusSchema = z.object({
  enabled: z.boolean(),
  running: z.enum(["none", "metadata", "thumbnails"]),
  metadata: z.object({
    done: z.number().int().nonnegative(),
    total: z.number().int().nonnegative(),
  }),
  thumbnails: z.object({
    done: z.number().int().nonnegative(),
    total: z.number().int().nonnegative(),
    stoppedForSpace: z.boolean(),
  }),
  lastErrorCode: z.string().nullable().optional(),
});

export type BackgroundStatus = z.infer<typeof BackgroundStatusSchema>;

export const ThumbnailStatsSchema = z.object({
  requested: z.number().int().nonnegative(),
  started: z.number().int().nonnegative(),
  completed: z.number().int().nonnegative(),
  dropped: z.number().int().nonnegative(),
  failed: z.number().int().nonnegative(),
  queuedNow: z.number().int().nonnegative(),
  queuedMax: z.number().int().nonnegative(),
});

export type ThumbnailStats = z.infer<typeof ThumbnailStatsSchema>;

export const CacheInfoSchema = z.object({
  usedBytes: z.number().int().nonnegative(),
  capBytes: z.number().int().positive(),
});

export type CacheInfo = z.infer<typeof CacheInfoSchema>;

export const FolderTreeNodeSchema = z.object({
  folderId: z.string(),
  parentId: z.string().nullable(),
  name: z.string(),
  assetCount: z.number().int().nonnegative(),
  subtreeCount: z.number().int().nonnegative(),
});

export type FolderTreeNode = z.infer<typeof FolderTreeNodeSchema>;

export const FilterOptionCountSchema = z.object({
  value: z.string(),
  count: z.number().int().nonnegative(),
});

export const FilterOptionsSchema = z.object({
  cameras: z.array(FilterOptionCountSchema),
  lenses: z.array(FilterOptionCountSchema),
});

export type FilterOptions = z.infer<typeof FilterOptionsSchema>;
