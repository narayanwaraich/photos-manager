import { Channel, invoke } from "@tauri-apps/api/core";
import { z } from "zod";
import {
  AppInfoSchema,
  type AppInfoDto,
  IpcErrorSchema,
  type CommandResult,
  RootSummarySchema,
  type RootSummary,
  AddRootResultSchema,
  type AddRootResult,
  RelocateRootResultSchema,
  type RelocateRootResult,
  RemoveRootPreviewSchema,
  type RemoveRootPreview,
  type AssetFilter,
  type ListAssetsRequest,
  ListAssetsResponseSchema,
  type ListAssetsResponse,
  AssetDetailSchema,
  type AssetDetail,
  AssetDetailsSchema,
  type AssetDetails,
  BackgroundStatusSchema,
  type BackgroundStatus,
  ThumbnailStatsSchema,
  type ThumbnailStats,
  CacheInfoSchema,
  type CacheInfo,
  FolderTreeNodeSchema,
  type FolderTreeNode,
  FilterOptionsSchema,
  type FilterOptions,
  StartScanResultSchema,
  type StartScanResult,
  ScanEventSchema,
  type ScanEvent,
} from "./schemas";

export * from "./errorCodes";
export * from "./schemas";
export * from "./thumbUrl";

/**
 * Common invocation helper for all typed Tauri commands.
 * Dispatches via Tauri invoke, safely parses the result using Zod,
 * and maps any thrown IPC or runtime error into a typed CommandResult without throwing.
 */
async function invokeCommand<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  schema: z.ZodType<T>,
): Promise<CommandResult<T>> {
  try {
    const raw = await invoke(cmd, args);
    const parsed = schema.safeParse(raw);
    if (!parsed.success) {
      return {
        status: "error",
        error: {
          code: "internal",
          message: `Malformed response from ${cmd}: ${parsed.error.message}`,
        },
      };
    }
    return { status: "ok", data: parsed.data };
  } catch (err: unknown) {
    const parsedError = IpcErrorSchema.safeParse(err);
    if (parsedError.success) {
      return { status: "error", error: parsedError.data };
    }
    return {
      status: "error",
      error: {
        code: "internal",
        message: err instanceof Error ? err.message : String(err),
      },
    };
  }
}

/**
 * Invokes the `get_app_info` Tauri command, validating the returned payload with Zod.
 */
export async function getAppInfo(): Promise<CommandResult<AppInfoDto>> {
  return invokeCommand("get_app_info", undefined, AppInfoSchema);
}

/**
 * Invokes the `list_roots` Tauri command, returning all library roots with volume details and reachable status.
 */
export async function listRoots(): Promise<CommandResult<RootSummary[]>> {
  return invokeCommand("list_roots", undefined, z.array(RootSummarySchema));
}

/**
 * Invokes the `add_root` Tauri command.
 * Note: Folder selection occurs in native Rust dialog; only an optional label crosses the boundary.
 */
export async function addRoot(label?: string): Promise<CommandResult<AddRootResult>> {
  return invokeCommand("add_root", label !== undefined ? { label } : undefined, AddRootResultSchema);
}

/**
 * Invokes the `relocate_root` Tauri command to re-attach an offline root at a new path.
 * Folder selection occurs in native Rust dialog; no path crosses from the WebView.
 */
export async function relocateRoot(rootId: string): Promise<CommandResult<RelocateRootResult>> {
  return invokeCommand("relocate_root", { rootId }, RelocateRootResultSchema);
}

/**
 * Invokes the `preview_remove_root` Tauri command, retrieving item counts prior to confirmation.
 */
export async function previewRemoveRoot(rootId: string): Promise<CommandResult<RemoveRootPreview>> {
  return invokeCommand("preview_remove_root", { rootId }, RemoveRootPreviewSchema);
}

/**
 * Invokes the `remove_root` Tauri command with verified expected file count.
 */
export async function removeRoot(
  rootId: string,
  expectedFiles: number,
): Promise<CommandResult<null>> {
  return invokeCommand("remove_root", { rootId, expectedFiles }, z.null());
}

/**
 * Starts an asynchronous scan of the given library root, streaming progress events via a Tauri Channel.
 * Validates each event against ScanEventSchema. If parsing fails, invokes onInvalidEvent (if provided)
 * and drops the event without fabricating a failed terminal event (Decision g, R3).
 */
export async function startScan(
  rootId: string,
  onEvent: (event: ScanEvent) => void,
  onInvalidEvent?: () => void,
): Promise<CommandResult<StartScanResult>> {
  const channel = new Channel<unknown>();
  channel.onmessage = (message: unknown) => {
    const parsed = ScanEventSchema.safeParse(message);
    if (parsed.success) {
      onEvent(parsed.data);
    } else {
      onInvalidEvent?.();
    }
  };
  return invokeCommand("start_scan", { rootId, onEvent: channel }, StartScanResultSchema);
}

/**
 * Cancels a running scan job by its job ID.
 */
export async function cancelScan(jobId: string): Promise<CommandResult<null>> {
  return invokeCommand("cancel_scan", { jobId }, z.null());
}

/**
 * Reads whether automatic scanning of changed folders is enabled (default off).
 */
export async function getAutoScan(): Promise<CommandResult<boolean>> {
  return invokeCommand("get_auto_scan", undefined, z.boolean());
}

/**
 * Persists the automatic scanning setting (`auto_scan` in `app_settings`).
 */
export async function setAutoScan(enabled: boolean): Promise<CommandResult<boolean>> {
  return invokeCommand("set_auto_scan", { enabled }, z.boolean());
}

/**
 * Counts catalog assets matching an optional filter (TASK-2B A1 c).
 */
export async function countAssets(
  filter: AssetFilter = {},
): Promise<CommandResult<number>> {
  return invokeCommand("count_assets", { filter }, z.number().int().nonnegative());
}

/**
 * Lists catalog assets with keyset pagination or offset windowing (default 200, max 1000).
 */
export async function listAssets(
  request: ListAssetsRequest = {},
): Promise<CommandResult<ListAssetsResponse>> {
  return invokeCommand("list_assets", { request }, ListAssetsResponseSchema);
}

/**
 * Fetches viewer detail metadata for a single asset (no filesystem paths).
 */
export async function getAsset(assetId: string): Promise<CommandResult<AssetDetail>> {
  return invokeCommand("get_asset", { assetId }, AssetDetailSchema);
}

/**
 * Updates the in-memory wanted thumbnail priority list (at most 600 asset IDs).
 */
export async function setWantedThumbnails(
  seq: number,
  ids: string[],
): Promise<CommandResult<null>> {
  return invokeCommand("set_wanted_thumbnails", { seq, ids }, z.null());
}

/**
 * Reads numeric thumbnail queue counters (dev strip / diagnostics; zero paths or IDs).
 */
export async function getThumbnailStats(): Promise<CommandResult<ThumbnailStats>> {
  return invokeCommand("get_thumbnail_stats", undefined, ThumbnailStatsSchema);
}

/**
 * Reads thumbnail cache usage and configured cap in decimal bytes.
 */
export async function getCacheInfo(): Promise<CommandResult<CacheInfo>> {
  return invokeCommand("get_cache_info", undefined, CacheInfoSchema);
}

/**
 * Updates the thumbnail cache cap (20 MB ..= 1 TB decimal) and triggers eviction if over cap.
 */
export async function setCacheCap(capBytes: number): Promise<CommandResult<CacheInfo>> {
  return invokeCommand("set_cache_cap", { capBytes }, CacheInfoSchema);
}

/**
 * Lists non-missing folders for one library root with direct and recursive subtree counts.
 */
export async function listFolders(
  rootId: string,
): Promise<CommandResult<FolderTreeNode[]>> {
  return invokeCommand("list_folders", { rootId }, z.array(FolderTreeNodeSchema));
}

/**
 * Fetches curated metadata, exposure, coordinates, and extraction status for one asset (no path, no dump).
 */
export async function getAssetDetails(assetId: string): Promise<CommandResult<AssetDetails>> {
  return invokeCommand("get_asset_details", { assetId }, AssetDetailsSchema);
}

/**
 * Reads whether background metadata and thumbnail preparation is enabled (default true).
 */
export async function getBackgroundWork(): Promise<CommandResult<boolean>> {
  return invokeCommand("get_background_work", undefined, z.boolean());
}

/**
 * Persists whether background metadata and thumbnail preparation is enabled.
 */
export async function setBackgroundWork(enabled: boolean): Promise<CommandResult<boolean>> {
  return invokeCommand("set_background_work", { enabled }, z.boolean());
}

/**
 * Reads numeric background metadata & thumbnail progress counts.
 */
export async function getBackgroundStatus(): Promise<CommandResult<BackgroundStatus>> {
  return invokeCommand("get_background_status", undefined, BackgroundStatusSchema);
}

/**
 * Manually wakes background metadata/thumbnail work ("Try again" action).
 */
export async function startBackgroundWork(): Promise<CommandResult<null>> {
  return invokeCommand("start_background_work", undefined, z.null());
}

/**
 * Lists up to 200 distinct camera models and lens models with visible asset counts.
 */
export async function listFilterOptions(): Promise<CommandResult<FilterOptions>> {
  return invokeCommand("list_filter_options", undefined, FilterOptionsSchema);
}
