export type DerivativeKind = "thumb_grid" | "preview";
export type ThumbPlatform = "macos" | "windows";

/**
 * Detects the host WebView platform shape for custom protocol URLs.
 * Kept separate from `thumbUrl` so `thumbUrl` itself remains purely parameterized.
 */
export function detectThumbPlatform(): ThumbPlatform {
  return typeof navigator !== "undefined" && navigator.userAgent.includes("Windows")
    ? "windows"
    : "macos";
}

/**
 * Builds the custom-protocol URL for an asset derivative (TASK-2A l, p).
 * Platform is passed explicitly so the URL builder never inspects environment globals.
 */
export function thumbUrl(
  assetId: string,
  kind: DerivativeKind,
  version: number | null | undefined,
  platform: ThumbPlatform,
): string {
  const base =
    platform === "windows"
      ? `http://asset-thumb.localhost/${assetId}/${kind}`
      : `asset-thumb://localhost/${assetId}/${kind}`;
  return version !== undefined && version !== null ? `${base}?v=${version}` : base;
}
