import { useCallback, useEffect, useRef, useState } from "react";
import { listFilterOptions, type FilterOptions } from "../lib/tauri";
import {
  chipsFromFilters,
  removeChip,
  type MegapixelPreset,
  type OrientationValue,
  type SearchFilters,
  type SizePreset,
} from "../lib/filterChips";

interface SearchBarProps {
  filters: SearchFilters;
  onChange: (next: SearchFilters) => void;
  disabled: boolean;
  viewerOpen: boolean;
  metadataDoneRevision: number;
}

const SEARCH_DEBOUNCE_MS = 250;

export function SearchBar({
  filters,
  onChange,
  disabled,
  viewerOpen,
  metadataDoneRevision,
}: SearchBarProps) {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const filtersRef = useRef<SearchFilters>(filters);
  filtersRef.current = filters;

  const [draftText, setDraftText] = useState<string>(filters.text ?? "");
  const [panelOpen, setPanelOpen] = useState<boolean>(false);
  const [options, setOptions] = useState<FilterOptions>({ cameras: [], lenses: [] });
  const [optionsLoading, setOptionsLoading] = useState<boolean>(false);

  // Sync draft text if `filters.text` changed externally (chip removal or Clear filters).
  useEffect(() => {
    setDraftText((prev) => ((filters.text ?? "") === prev ? prev : (filters.text ?? "")));
  }, [filters.text]);

  useEffect(() => {
    return () => {
      if (debounceRef.current !== null) {
        clearTimeout(debounceRef.current);
      }
    };
  }, []);

  // Ctrl/Cmd+F focuses search input (TASK-3A B5).
  useEffect(() => {
    const onWindowKeyDown = (e: KeyboardEvent) => {
      if (disabled || viewerOpen) return;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        inputRef.current?.focus();
        inputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onWindowKeyDown);
    return () => window.removeEventListener("keydown", onWindowKeyDown);
  }, [disabled, viewerOpen]);

  const loadOptions = useCallback(async () => {
    setOptionsLoading(true);
    const res = await listFilterOptions();
    if (res.status === "ok") {
      setOptions(res.data);
    }
    setOptionsLoading(false);
  }, []);

  // Load distinct cameras/lenses when filter panel opens or metadata work finishes (never per keystroke).
  useEffect(() => {
    if (!panelOpen || disabled) return;
    void loadOptions();
  }, [panelOpen, disabled, metadataDoneRevision, loadOptions]);

  const handleTextChange = (value: string) => {
    setDraftText(value);
    if (debounceRef.current !== null) {
      clearTimeout(debounceRef.current);
    }
    debounceRef.current = setTimeout(() => {
      debounceRef.current = null;
      const trimmed = value.trim();
      const nextText = trimmed.length > 0 ? trimmed : undefined;
      if ((filtersRef.current.text ?? undefined) !== nextText) {
        onChange({ ...filtersRef.current, text: nextText });
      }
    }, SEARCH_DEBOUNCE_MS);
  };

  const handleClearTextNow = () => {
    if (debounceRef.current !== null) {
      clearTimeout(debounceRef.current);
      debounceRef.current = null;
    }
    setDraftText("");
    if (filtersRef.current.text !== undefined) {
      const next = { ...filtersRef.current };
      delete next.text;
      onChange(next);
    }
  };

  const chips = chipsFromFilters(filters);

  return (
    <div style={{ marginBottom: "0.75rem" }}>
      <div style={{ display: "flex", gap: "0.5rem", alignItems: "center", flexWrap: "wrap" }}>
        <input
          ref={inputRef}
          type="search"
          aria-label="Search photos"
          placeholder="Search filenames, captions, cameras… (Ctrl/Cmd+F)"
          disabled={disabled}
          value={draftText}
          onChange={(e) => handleTextChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              handleClearTextNow();
            }
          }}
          style={{
            flex: "1 1 260px",
            padding: "0.45rem 0.7rem",
            borderRadius: "6px",
            border: "1px solid #cbd5e1",
            fontSize: "0.9rem",
            backgroundColor: disabled ? "#f1f5f9" : "#ffffff",
            color: "#0f172a",
          }}
        />
        <button
          type="button"
          className="pg-btn"
          disabled={disabled}
          aria-expanded={panelOpen}
          onClick={() => setPanelOpen((prev) => !prev)}
          style={{
            padding: "0.45rem 0.85rem",
            borderRadius: "6px",
            border: "1px solid #cbd5e1",
            backgroundColor: panelOpen ? "#e2e8f0" : "#ffffff",
            color: "#0f172a",
            cursor: disabled ? "not-allowed" : "pointer",
            fontWeight: 600,
            fontSize: "0.88rem",
          }}
        >
          Filters
        </button>
        {chips.length > 0 && (
          <button
            type="button"
            className="pg-btn"
            disabled={disabled}
            onClick={() => {
              handleClearTextNow();
              onChange({});
            }}
            style={{
              padding: "0.45rem 0.75rem",
              borderRadius: "6px",
              border: "1px solid #cbd5e1",
              backgroundColor: "#ffffff",
              color: "#334155",
              cursor: disabled ? "not-allowed" : "pointer",
              fontSize: "0.85rem",
            }}
          >
            Clear filters
          </button>
        )}
      </div>

      {panelOpen && !disabled && (
        <div
          style={{
            marginTop: "0.6rem",
            padding: "0.75rem",
            border: "1px solid #cbd5e1",
            borderRadius: "6px",
            backgroundColor: "#f8fafc",
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(175px, 1fr))",
            gap: "0.65rem",
            fontSize: "0.84rem",
          }}
        >
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>Date from</span>
            <input
              type="date"
              value={filters.dateFrom ?? ""}
              onChange={(e) =>
                onChange({ ...filters, dateFrom: e.target.value || undefined })
              }
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>Date to</span>
            <input
              type="date"
              value={filters.dateTo ?? ""}
              onChange={(e) =>
                onChange({ ...filters, dateTo: e.target.value || undefined })
              }
            />
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>File size</span>
            <select
              className="pg-select"
              value={filters.sizePreset ?? ""}
              onChange={(e) =>
                onChange({
                  ...filters,
                  sizePreset: (e.target.value || undefined) as SizePreset | undefined,
                })
              }
            >
              <option value="">Any size</option>
              <option value="under1mb">Under 1 MB</option>
              <option value="1to10mb">1 to 10 MB</option>
              <option value="over10mb">Over 10 MB</option>
              <option value="over50mb">Over 50 MB</option>
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>Resolution</span>
            <select
              className="pg-select"
              value={filters.megapixelsMin ? String(filters.megapixelsMin) : ""}
              onChange={(e) =>
                onChange({
                  ...filters,
                  megapixelsMin: e.target.value
                    ? (Number(e.target.value) as MegapixelPreset)
                    : undefined,
                })
              }
            >
              <option value="">Any resolution</option>
              <option value="2">At least 2 MP</option>
              <option value="8">At least 8 MP</option>
              <option value="12">At least 12 MP</option>
              <option value="24">At least 24 MP</option>
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>Orientation</span>
            <select
              className="pg-select"
              value={filters.orientation ?? ""}
              onChange={(e) =>
                onChange({
                  ...filters,
                  orientation: (e.target.value || undefined) as OrientationValue | undefined,
                })
              }
            >
              <option value="">Any orientation</option>
              <option value="landscape">Landscape</option>
              <option value="portrait">Portrait</option>
              <option value="square">Square</option>
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>
              Camera{optionsLoading ? " (loading…)" : ""}
            </span>
            <select
              className="pg-select"
              value={filters.camera ?? ""}
              onChange={(e) =>
                onChange({ ...filters, camera: e.target.value || undefined })
              }
            >
              <option value="">All cameras</option>
              {options.cameras.map((cam) => (
                <option key={cam.value} value={cam.value}>
                  {cam.value} ({cam.count})
                </option>
              ))}
            </select>
          </label>
          <label style={{ display: "flex", flexDirection: "column", gap: "0.2rem" }}>
            <span style={{ color: "#334155", fontWeight: 600 }}>Lens</span>
            <select
              className="pg-select"
              value={filters.lens ?? ""}
              onChange={(e) =>
                onChange({ ...filters, lens: e.target.value || undefined })
              }
            >
              <option value="">All lenses</option>
              {options.lenses.map((lens) => (
                <option key={lens.value} value={lens.value}>
                  {lens.value} ({lens.count})
                </option>
              ))}
            </select>
          </label>
          <div style={{ display: "flex", flexDirection: "column", gap: "0.4rem", justifyContent: "center" }}>
            <label style={{ display: "flex", alignItems: "center", gap: "0.4rem", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={Boolean(filters.hasLocation)}
                onChange={(e) =>
                  onChange({ ...filters, hasLocation: e.target.checked || undefined })
                }
              />
              <span>Has location</span>
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: "0.4rem", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={Boolean(filters.favouriteOnly)}
                onChange={(e) =>
                  onChange({ ...filters, favouriteOnly: e.target.checked || undefined })
                }
              />
              <span>Favourites only</span>
            </label>
          </div>
        </div>
      )}

      {chips.length > 0 && (
        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            gap: "0.4rem",
            marginTop: "0.5rem",
          }}
        >
          {chips.map((chip) => (
            <button
              key={chip.key}
              type="button"
              className="pg-btn"
              onClick={() => {
                if (chip.key === "text") {
                  handleClearTextNow();
                } else {
                  onChange(removeChip(filters, chip.key));
                }
              }}
              aria-label={`Remove filter ${chip.label}`}
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: "0.35rem",
                padding: "0.2rem 0.55rem",
                borderRadius: "999px",
                border: "1px solid #cbd5e1",
                backgroundColor: "#e2e8f0",
                color: "#0f172a",
                fontSize: "0.8rem",
                cursor: "pointer",
              }}
            >
              <span>{chip.label}</span>
              <span aria-hidden="true">×</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
