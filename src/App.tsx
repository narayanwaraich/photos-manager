import { useCallback, useEffect, useState } from "react";
import { getAppInfo, type AppInfoDto, type RootSummary } from "./lib/tauri";
import { LibraryFolders } from "./components/LibraryFolders";
import { FolderTree, type LibrarySelection } from "./components/FolderTree";
import { PhotoGrid } from "./components/PhotoGrid";

const STARTUP_RETRY_DELAY_MS = 100;
const STARTUP_MAX_RETRIES = 50;

function isUnmanagedStateError(message: string): boolean {
  const lower = message.toLowerCase();
  return lower.includes("state not managed") || lower.includes("before manage");
}

export default function App() {
  const [appInfo, setAppInfo] = useState<AppInfoDto | null>(null);
  const [appInfoError, setAppInfoError] = useState<string | null>(null);
  const [libraryRevision, setLibraryRevision] = useState<number>(0);
  const [liveRoots, setLiveRoots] = useState<RootSummary[] | null>(null);
  const [selectedFilter, setSelectedFilter] = useState<LibrarySelection>({ kind: "all" });
  const [viewerOpen, setViewerOpen] = useState<boolean>(false);

  const handleLibraryChanged = useCallback(() => {
    setLibraryRevision((prev) => prev + 1);
  }, []);

  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const loadAppInfo = async (attempt: number) => {
      const res = await getAppInfo();
      if (!active) return;
      if (res.status === "ok") {
        setAppInfo(res.data);
        return;
      }

      if (isUnmanagedStateError(res.error.message)) {
        if (attempt < STARTUP_MAX_RETRIES) {
          timer = setTimeout(() => {
            void loadAppInfo(attempt + 1);
          }, STARTUP_RETRY_DELAY_MS);
          return;
        }
        // Never show raw Tauri "state not managed" text in the UI (risk 55).
        setAppInfoError("The application could not finish starting. Please restart it.");
        return;
      }

      setAppInfoError(`${res.error.code}: ${res.error.message}`);
    };

    void loadAppInfo(0);
    return () => {
      active = false;
      if (timer !== undefined) {
        clearTimeout(timer);
      }
    };
  }, []);

  if (!appInfo && !appInfoError) {
    return (
      <main style={{ padding: "2rem", fontFamily: "system-ui, sans-serif" }}>
        <h1>Photos Manager</h1>
        <p>Starting…</p>
      </main>
    );
  }

  return (
    <main inert={viewerOpen} style={{ padding: "2rem", fontFamily: "system-ui, sans-serif" }}>
      <h1>Photos Manager</h1>

      <section style={{ marginTop: "1rem", padding: "1rem", border: "1px solid #cbd5e1", borderRadius: "8px" }}>
        <h2 style={{ marginTop: 0 }}>App Info</h2>
        {appInfo && (
          <div>
            <p><strong>App Version:</strong> {appInfo.appVersion}</p>
            <p><strong>Platform Encoding:</strong> {appInfo.platformEncoding}</p>
            <p><strong>Migrations Applied:</strong> {appInfo.migrationsApplied}</p>
          </div>
        )}
        {appInfoError && (
          <p style={{ color: "#991b1b" }}>Error loading app info: {appInfoError}</p>
        )}
      </section>

      {appInfo && (
        <>
          <LibraryFolders
            onLibraryChanged={handleLibraryChanged}
            onRootsUpdated={setLiveRoots}
          />
          <div
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: "1rem",
              marginTop: "1.5rem",
            }}
          >
            <FolderTree
              roots={liveRoots ?? []}
              selection={selectedFilter}
              onSelect={setSelectedFilter}
              refreshSignal={libraryRevision}
            />
            <div style={{ flex: 1, minWidth: 0 }}>
              <PhotoGrid
                refreshSignal={libraryRevision}
                liveRoots={liveRoots}
                filter={selectedFilter}
                viewerOpen={viewerOpen}
                onViewerOpenChange={setViewerOpen}
              />
            </div>
          </div>
        </>
      )}
    </main>
  );
}
