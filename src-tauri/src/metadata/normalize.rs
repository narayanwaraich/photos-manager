use serde_json::{Map, Value};

/// Current metadata normalization schema/extractor version (TASK-3A A3).
/// Incrementing this causes the catalogue queue to re-extract older rows.
pub const METADATA_VERSION: i64 = 1;

/// Combined byte cap across `exif_json`, `iptc_json`, and `xmp_json` (256 KiB, TASK-3A A5).
pub const MAX_DUMP_BYTES: usize = 256 * 1024;

/// Exact ExifTool error string for an unrecognized file format (verified on ExifTool 13.55).
pub const EXIFTOOL_UNKNOWN_FILE_TYPE: &str = "Unknown file type";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataExtractionStatus {
    Success,
    Partial,
    Failed,
    Unsupported,
}

impl MetadataExtractionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedAssetMetadata {
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub orientation: Option<i64>,
    pub date_taken_ms: Option<i64>,
    pub date_taken_source: Option<&'static str>,
    pub date_taken_raw: Option<String>,
    pub tz_offset_min: Option<i64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub iso: Option<i64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub caption: Option<String>,
    pub extraction_status: MetadataExtractionStatus,
    pub error_code: Option<&'static str>,
    pub exif_json: Option<String>,
    pub iptc_json: Option<String>,
    pub xmp_json: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DumpParts {
    pub exif: Map<String, Value>,
    pub iptc: Map<String, Value>,
    pub xmp: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CappedDump {
    pub exif_json: Option<String>,
    pub iptc_json: Option<String>,
    pub xmp_json: Option<String>,
    pub truncated: bool,
}

/// Returns `true` when `year` is a Gregorian leap year (1900 is not, 2000 is).
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the number of days in `(year, month)` for `month` in `1..=12`.
pub fn days_in_month(year: i32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// Hand-written civil date to Unix days since 1970-01-01 (no date crate).
/// Validates Gregorian calendar bounds including leap years.
pub fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    let max_day = days_in_month(year, month)?;
    if day == 0 || day > max_day {
        return None;
    }
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Converts a validated wall-clock civil date/time into milliseconds since Unix epoch read as UTC (D58).
pub fn civil_datetime_to_utc_ms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
) -> Option<i64> {
    if hour >= 24 || min >= 60 || sec >= 60 {
        return None;
    }
    let days = days_from_civil(year, month, day)?;
    let secs_of_day = i64::from(hour) * 3600 + i64::from(min) * 60 + i64::from(sec);
    Some(days * 86_400_000 + secs_of_day * 1000)
}

fn parse_ascii_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let s = std::str::from_utf8(bytes).ok()?;
    s.parse::<u32>().ok()
}

/// Parses an offset string like `+05:30`, `-08:00`, `+0530`, `-05`, or `Z` into minutes.
pub fn parse_tz_offset_minutes(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if s == "Z" || s == "z" {
        return Some(0);
    }
    let bytes = s.as_bytes();
    let sign: i64 = match *bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &bytes[1..];
    let (hh, mm) = match rest.len() {
        2 => (parse_ascii_u32(rest)?, 0),
        4 => (parse_ascii_u32(&rest[0..2])?, parse_ascii_u32(&rest[2..4])?),
        5 if rest[2] == b':' => (parse_ascii_u32(&rest[0..2])?, parse_ascii_u32(&rest[3..5])?),
        _ => return None,
    };
    if hh > 18 || mm >= 60 {
        return None;
    }
    let total = sign * (i64::from(hh) * 60 + i64::from(mm));
    if (-18 * 60..=18 * 60).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// Parses an EXIF date/time string (`YYYY:MM:DD HH:MM:SS[.fff][Z|±HH:MM]`) as wall-clock UTC ms + optional tz offset.
pub fn parse_exif_date_time(raw: &str, now_year: i32) -> Option<(i64, Option<i64>)> {
    let trimmed = raw.trim();
    let b = trimmed.as_bytes();
    // Minimum: YYYY:MM:DD HH:MM:SS (19 bytes)
    if b.len() < 19 {
        return None;
    }
    if !((b[4] == b':' || b[4] == b'-') && (b[7] == b':' || b[7] == b'-')) {
        return None;
    }
    if !(b[10] == b' ' || b[10] == b'T') {
        return None;
    }
    if b[13] != b':' || b[16] != b':' {
        return None;
    }

    let year = parse_ascii_u32(&b[0..4])? as i32;
    let month = parse_ascii_u32(&b[5..7])?;
    let day = parse_ascii_u32(&b[8..10])?;
    let hour = parse_ascii_u32(&b[11..13])?;
    let min = parse_ascii_u32(&b[14..16])?;
    let sec = parse_ascii_u32(&b[17..19])?;

    if !(1900..=(now_year + 1)).contains(&year) {
        return None;
    }
    let ms = civil_datetime_to_utc_ms(year, month, day, hour, min, sec)?;

    let mut idx = 19;
    // Skip optional fractional seconds `.123456`
    if idx < b.len() && b[idx] == b'.' {
        idx += 1;
        let frac_start = idx;
        while idx < b.len() && b[idx].is_ascii_digit() {
            idx += 1;
        }
        if idx == frac_start {
            return None;
        }
    }

    let rest = std::str::from_utf8(&b[idx..]).ok()?.trim();
    let tz_offset_min = if rest.is_empty() {
        None
    } else {
        Some(parse_tz_offset_minutes(rest)?)
    };

    Some((ms, tz_offset_min))
}

fn try_parse_time_at(b: &[u8], start: usize) -> Option<(u32, u32, u32, usize)> {
    if start + 6 > b.len() {
        return None;
    }
    let hh = parse_ascii_u32(&b[start..start + 2])?;
    let (mm, ss, end_idx) = if start + 8 <= b.len()
        && matches!(b[start + 2], b':' | b'.' | b'-')
        && b[start + 5] == b[start + 2]
    {
        let mm = parse_ascii_u32(&b[start + 3..start + 5])?;
        let ss = parse_ascii_u32(&b[start + 6..start + 8])?;
        (mm, ss, start + 8)
    } else if b[start + 2].is_ascii_digit() {
        let mm = parse_ascii_u32(&b[start + 2..start + 4])?;
        let ss = parse_ascii_u32(&b[start + 4..start + 6])?;
        let mut end = start + 6;
        // Allow up to 3 trailing millisecond digits (e.g. PXL_20240314_101530123)
        let mut extra = 0;
        while end < b.len() && b[end].is_ascii_digit() && extra < 4 {
            end += 1;
            extra += 1;
        }
        if extra == 4 {
            return None;
        }
        (mm, ss, end)
    } else {
        return None;
    };

    if end_idx < b.len() && b[end_idx].is_ascii_digit() {
        return None;
    }
    if hh >= 24 || mm >= 60 || ss >= 60 {
        return None;
    }
    Some((hh, mm, ss, end_idx))
}

/// Hand-written character scanner extracting a wall-clock date (and optional time)
/// from a file name only (never folder names), without `regex` (TASK-3A A4).
pub fn parse_filename_date(file_name: &str, now_year: i32) -> Option<(i64, String)> {
    // Strip the final file extension so `.png` / `.jpg` is never mistaken for part of the time.
    let stem = match file_name.rfind('.') {
        Some(dot) if dot > 0 => &file_name[..dot],
        _ => file_name,
    };
    let b = stem.as_bytes();
    let len = b.len();

    let mut i = 0;
    while i + 8 <= len {
        // Must start at a non-digit boundary
        if i > 0 && b[i - 1].is_ascii_digit() {
            i += 1;
            continue;
        }

        let Some(year_u32) = parse_ascii_u32(&b[i..i + 4]) else {
            i += 1;
            continue;
        };
        let year = year_u32 as i32;
        if !(1900..=(now_year + 1)).contains(&year) {
            i += 1;
            continue;
        }

        let (month, day, after_date) =
            if i + 10 <= len && matches!(b[i + 4], b'-' | b'_') && b[i + 7] == b[i + 4] {
                let (Some(m), Some(d)) = (
                    parse_ascii_u32(&b[i + 5..i + 7]),
                    parse_ascii_u32(&b[i + 8..i + 10]),
                ) else {
                    i += 1;
                    continue;
                };
                (m, d, i + 10)
            } else {
                let (Some(m), Some(d)) = (
                    parse_ascii_u32(&b[i + 4..i + 6]),
                    parse_ascii_u32(&b[i + 6..i + 8]),
                ) else {
                    i += 1;
                    continue;
                };
                (m, d, i + 8)
            };

        // Date digits must not continue directly into unrelated extra digits unless a valid time follows.
        let (hh, mm, ss, end_idx) = if after_date < len && b[after_date].is_ascii_digit() {
            // Compact YYYYMMDDHHMMSS without separator
            if let Some((h, m, s, t_end)) = try_parse_time_at(b, after_date) {
                (h, m, s, t_end)
            } else {
                i += 1;
                continue;
            }
        } else {
            // Check for `" at "`, `'_'`, `'-'`, `' '`, or `'T'` followed by HH[:.-]?MM[:.-]?SS
            let time_start = if after_date + 4 <= len
                && b[after_date..after_date + 4].eq_ignore_ascii_case(b" at ")
            {
                Some(after_date + 4)
            } else if after_date < len && matches!(b[after_date], b'_' | b'-' | b' ' | b'T' | b't')
            {
                Some(after_date + 1)
            } else {
                None
            };

            if let Some(ts) = time_start.and_then(|s| try_parse_time_at(b, s)) {
                (ts.0, ts.1, ts.2, ts.3)
            } else {
                (0, 0, 0, after_date)
            }
        };

        if let Some(ms) = civil_datetime_to_utc_ms(year, month, day, hh, mm, ss) {
            let matched = std::str::from_utf8(&b[i..end_idx])
                .ok()
                .map(str::to_string)?;
            return Some((ms, matched));
        }

        i += 1;
    }

    None
}

fn clean_bounded_text(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded: String = trimmed.chars().take(max_chars).collect();
    let final_trimmed = bounded.trim();
    if final_trimmed.is_empty() {
        None
    } else {
        Some(final_trimmed.to_string())
    }
}

fn lookup_str<'a>(map: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for &key in keys {
        if let Some(val) = map.get(key) {
            if let Some(s) = val.as_str() {
                if !s.trim().is_empty() {
                    return Some(s);
                }
            }
        }
    }
    None
}

fn lookup_i64(map: &Map<String, Value>, keys: &[&str]) -> Option<i64> {
    for &key in keys {
        if let Some(val) = map.get(key) {
            if let Some(n) = val.as_i64() {
                return Some(n);
            }
            if let Some(n) = val.as_u64() {
                if let Ok(v) = i64::try_from(n) {
                    return Some(v);
                }
            }
            if let Some(f) = val.as_f64() {
                if f.is_finite() && f.fract() == 0.0 {
                    return Some(f as i64);
                }
            }
            if let Some(s) = val.as_str() {
                if let Ok(v) = s.trim().parse::<i64>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn lookup_f64(map: &Map<String, Value>, keys: &[&str]) -> Option<f64> {
    for &key in keys {
        if let Some(val) = map.get(key) {
            if let Some(f) = val.as_f64() {
                if f.is_finite() {
                    return Some(f);
                }
            }
            if let Some(s) = val.as_str() {
                if let Ok(f) = s.trim().parse::<f64>() {
                    if f.is_finite() {
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}

/// Normalizes GPS latitude & longitude into signed decimal degrees (S and W negative).
/// Supports both `Composite:GPSLatitude`/`GPSLongitude` (signed) and `GPS:GPSLatitude`/`GPSLongitude`
/// paired with `GPSLatitudeRef`/`GPSLongitudeRef`. Rejects `(0, 0)` and out-of-range values.
pub fn normalize_gps(map: &Map<String, Value>) -> Option<(f64, f64)> {
    let lat_ref = lookup_str(
        map,
        &[
            "GPS:GPSLatitudeRef",
            "EXIF:GPSLatitudeRef",
            "GPSLatitudeRef",
        ],
    );
    let lon_ref = lookup_str(
        map,
        &[
            "GPS:GPSLongitudeRef",
            "EXIF:GPSLongitudeRef",
            "GPSLongitudeRef",
        ],
    );

    let raw_lat = if let (Some(val), Some(r)) = (
        lookup_f64(map, &["GPS:GPSLatitude", "EXIF:GPSLatitude", "GPSLatitude"]),
        lat_ref,
    ) {
        let sign = match r.trim().to_ascii_uppercase().as_str() {
            "S" | "SOUTH" => -1.0,
            "N" | "NORTH" => 1.0,
            _ => return None,
        };
        Some(sign * val.abs())
    } else {
        lookup_f64(
            map,
            &[
                "Composite:GPSLatitude",
                "XMP:GPSLatitude",
                "XMP-exif:GPSLatitude",
                "GPS:GPSLatitude",
                "GPSLatitude",
            ],
        )
    };

    let raw_lon = if let (Some(val), Some(r)) = (
        lookup_f64(
            map,
            &["GPS:GPSLongitude", "EXIF:GPSLongitude", "GPSLongitude"],
        ),
        lon_ref,
    ) {
        let sign = match r.trim().to_ascii_uppercase().as_str() {
            "W" | "WEST" => -1.0,
            "E" | "EAST" => 1.0,
            _ => return None,
        };
        Some(sign * val.abs())
    } else {
        lookup_f64(
            map,
            &[
                "Composite:GPSLongitude",
                "XMP:GPSLongitude",
                "XMP-exif:GPSLongitude",
                "GPS:GPSLongitude",
                "GPSLongitude",
            ],
        )
    };

    let (lat, lon) = match (raw_lat, raw_lon) {
        (Some(la), Some(lo)) => (la, lo),
        _ => return None,
    };

    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    if lat == 0.0 && lon == 0.0 {
        return None;
    }

    Some((lat, lon))
}

#[derive(Clone, Copy)]
enum DumpGroup {
    Exif,
    Iptc,
    Xmp,
}

fn serialize_map_opt(map: &Map<String, Value>) -> Option<String> {
    if map.is_empty() {
        None
    } else {
        serde_json::to_string(map).ok()
    }
}

/// Splits an ExifTool `-G1` item into `exif`, `iptc`, and `xmp` maps, omitting `SourceFile`,
/// every `System:*` key, and `ExifTool:Error` (which may carry filesystem paths).
pub fn split_dump_parts(item: &Map<String, Value>) -> DumpParts {
    let mut parts = DumpParts::default();
    for (k, v) in item {
        if k == "SourceFile" || k == "ExifTool:Error" || k == "Error" {
            continue;
        }
        if let Some((group, _tag)) = k.split_once(':') {
            if group == "System" {
                continue;
            }
            if group.starts_with("XMP") {
                parts.xmp.insert(k.clone(), v.clone());
            } else if group == "IPTC" {
                parts.iptc.insert(k.clone(), v.clone());
            } else {
                parts.exif.insert(k.clone(), v.clone());
            }
        } else {
            parts.exif.insert(k.clone(), v.clone());
        }
    }
    parts
}

/// Enforces the combined byte cap across `exif_json`, `iptc_json`, and `xmp_json` by removing
/// the keys with the longest serialized values first until the combined text fits within `cap_bytes`.
pub fn cap_dump(mut parts: DumpParts, cap_bytes: usize) -> CappedDump {
    let total_bytes = |p: &DumpParts| -> usize {
        serialize_map_opt(&p.exif).map_or(0, |s| s.len())
            + serialize_map_opt(&p.iptc).map_or(0, |s| s.len())
            + serialize_map_opt(&p.xmp).map_or(0, |s| s.len())
    };

    if total_bytes(&parts) <= cap_bytes {
        return CappedDump {
            exif_json: serialize_map_opt(&parts.exif),
            iptc_json: serialize_map_opt(&parts.iptc),
            xmp_json: serialize_map_opt(&parts.xmp),
            truncated: false,
        };
    }

    // Rank all keys by serialized value byte length descending (longest values removed first).
    let mut entries: Vec<(usize, DumpGroup, String)> = Vec::new();
    for (k, v) in &parts.exif {
        let v_len = serde_json::to_string(v).map_or(0, |s| s.len());
        entries.push((v_len + k.len(), DumpGroup::Exif, k.clone()));
    }
    for (k, v) in &parts.iptc {
        let v_len = serde_json::to_string(v).map_or(0, |s| s.len());
        entries.push((v_len + k.len(), DumpGroup::Iptc, k.clone()));
    }
    for (k, v) in &parts.xmp {
        let v_len = serde_json::to_string(v).map_or(0, |s| s.len());
        entries.push((v_len + k.len(), DumpGroup::Xmp, k.clone()));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));

    for (_, group, key) in entries {
        match group {
            DumpGroup::Exif => {
                parts.exif.remove(&key);
            }
            DumpGroup::Iptc => {
                parts.iptc.remove(&key);
            }
            DumpGroup::Xmp => {
                parts.xmp.remove(&key);
            }
        }
        if total_bytes(&parts) <= cap_bytes {
            break;
        }
    }

    CappedDump {
        exif_json: serialize_map_opt(&parts.exif),
        iptc_json: serialize_map_opt(&parts.iptc),
        xmp_json: serialize_map_opt(&parts.xmp),
        truncated: true,
    }
}

/// Builds a fallback-only `NormalizedAssetMetadata` for files where ExifTool could not produce an item.
pub fn fallback_failed_metadata(
    file_name: &str,
    file_modified_at_ms: i64,
    error_code: &'static str,
    now_year: i32,
) -> NormalizedAssetMetadata {
    let (date_taken_ms, date_taken_source, date_taken_raw) =
        if let Some((ms, raw)) = parse_filename_date(file_name, now_year) {
            (Some(ms), Some("filename"), Some(raw))
        } else {
            (Some(file_modified_at_ms), Some("file_mtime"), None)
        };

    NormalizedAssetMetadata {
        width: None,
        height: None,
        orientation: None,
        date_taken_ms,
        date_taken_source,
        date_taken_raw,
        tz_offset_min: None,
        camera_make: None,
        camera_model: None,
        lens_model: None,
        iso: None,
        aperture: None,
        shutter_speed: None,
        focal_length: None,
        latitude: None,
        longitude: None,
        caption: None,
        extraction_status: MetadataExtractionStatus::Failed,
        error_code: Some(error_code),
        exif_json: None,
        iptc_json: None,
        xmp_json: None,
        truncated: false,
    }
}

fn lookup_image_dimension(map: &Map<String, Value>, suffix: &str, is_raw: bool) -> Option<i64> {
    let preferred_non_raw = [
        format!("File:{suffix}"),
        format!("PNG:{suffix}"),
        format!("RIFF:{suffix}"),
        format!("BMP:{suffix}"),
        format!("GIF:{suffix}"),
        format!("IFD0:{suffix}"),
        format!("EXIF:{suffix}"),
        format!("QuickTime:{suffix}"),
        format!("SVG:{suffix}"),
        suffix.to_string(),
    ];
    let preferred_raw = [
        format!("ExifIFD:Exif{suffix}"),
        format!("IFD0:{suffix}"),
        format!("EXIF:{suffix}"),
        format!("File:{suffix}"),
        suffix.to_string(),
    ];
    let keys = if is_raw {
        &preferred_raw[..]
    } else {
        &preferred_non_raw[..]
    };
    for key in keys {
        if let Some(v) = lookup_i64(map, &[key.as_str()]) {
            if v > 0 {
                return Some(v);
            }
        }
    }
    if !is_raw {
        let colon_suffix = format!(":{suffix}");
        for (k, v) in map {
            if k.ends_with(&colon_suffix)
                && !k.starts_with("Preview")
                && !k.starts_with("Thumbnail")
            {
                if let Some(n) = v.as_i64().filter(|&x| x > 0) {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Normalizes a single ExifTool `-j -n -m -G1` JSON object into `NormalizedAssetMetadata` (TASK-3A A4–A6).
pub fn normalize_exiftool_item(
    item: &Map<String, Value>,
    file_name: &str,
    file_modified_at_ms: i64,
    is_raw: bool,
    now_year: i32,
) -> NormalizedAssetMetadata {
    let error_text = lookup_str(item, &["ExifTool:Error", "Error"]);
    if let Some(err_str) = error_text {
        let is_unknown = err_str.trim() == EXIFTOOL_UNKNOWN_FILE_TYPE;
        let mut out = fallback_failed_metadata(
            file_name,
            file_modified_at_ms,
            if is_unknown { "" } else { "exiftool_error" },
            now_year,
        );
        if is_unknown {
            out.extraction_status = MetadataExtractionStatus::Unsupported;
            out.error_code = None;
        }
        return out;
    }

    let warning_present = lookup_str(item, &["ExifTool:Warning", "Warning"]).is_some();

    // Size & orientation (never from embedded RAW preview).
    let width = lookup_image_dimension(item, "ImageWidth", is_raw);
    let height = lookup_image_dimension(item, "ImageHeight", is_raw);

    let (width, height) = match (width, height) {
        (Some(w), Some(h)) => (Some(w), Some(h)),
        _ => (None, None),
    };

    let orientation = lookup_i64(
        item,
        &["IFD0:Orientation", "EXIF:Orientation", "Orientation"],
    )
    .filter(|&o| (1..=8).contains(&o));

    // Date taken priority: DateTimeOriginal -> CreateDate -> ModifyDate -> filename -> file_mtime (D58).
    let offset_original = lookup_str(
        item,
        &[
            "ExifIFD:OffsetTimeOriginal",
            "EXIF:OffsetTimeOriginal",
            "OffsetTimeOriginal",
        ],
    )
    .and_then(parse_tz_offset_minutes);
    let offset_digitized = lookup_str(
        item,
        &[
            "ExifIFD:OffsetTimeDigitized",
            "EXIF:OffsetTimeDigitized",
            "OffsetTimeDigitized",
        ],
    )
    .and_then(parse_tz_offset_minutes);
    let offset_general = lookup_str(
        item,
        &["ExifIFD:OffsetTime", "EXIF:OffsetTime", "OffsetTime"],
    )
    .and_then(parse_tz_offset_minutes);

    let mut has_exif_date = false;
    let mut date_taken_ms = None;
    let mut date_taken_source = None;
    let mut date_taken_raw = None;
    let mut tz_offset_min = None;

    let exif_candidates: [(&[&str], &'static str, Option<i64>); 3] = [
        (
            &[
                "ExifIFD:DateTimeOriginal",
                "IFD0:DateTimeOriginal",
                "EXIF:DateTimeOriginal",
                "XMP-exif:DateTimeOriginal",
                "XMP-photoshop:DateCreated",
                "QuickTime:DateTimeOriginal",
                "DateTimeOriginal",
            ],
            "exif_original",
            offset_original.or(offset_general),
        ),
        (
            &[
                "ExifIFD:CreateDate",
                "IFD0:CreateDate",
                "EXIF:CreateDate",
                "XMP-xmp:CreateDate",
                "QuickTime:CreateDate",
                "CreateDate",
            ],
            "exif_create",
            offset_digitized.or(offset_general),
        ),
        (
            &[
                "IFD0:ModifyDate",
                "ExifIFD:ModifyDate",
                "EXIF:ModifyDate",
                "XMP-xmp:ModifyDate",
                "QuickTime:ModifyDate",
                "ModifyDate",
            ],
            "exif_modify",
            offset_general,
        ),
    ];

    for (keys, src, fallback_tz) in exif_candidates {
        if let Some(raw_str) = lookup_str(item, keys) {
            if let Some((ms, inline_tz)) = parse_exif_date_time(raw_str, now_year) {
                has_exif_date = true;
                date_taken_ms = Some(ms);
                date_taken_source = Some(src);
                date_taken_raw = clean_bounded_text(raw_str, 64);
                tz_offset_min = inline_tz.or(fallback_tz);
                break;
            }
        }
    }

    if !has_exif_date {
        if let Some((ms, raw)) = parse_filename_date(file_name, now_year) {
            date_taken_ms = Some(ms);
            date_taken_source = Some("filename");
            date_taken_raw = Some(raw);
        } else {
            date_taken_ms = Some(file_modified_at_ms);
            date_taken_source = Some("file_mtime");
            date_taken_raw = None;
        }
    }

    // Camera & lens (trimmed, control chars stripped, max 100 chars).
    let camera_make = lookup_str(
        item,
        &[
            "IFD0:Make",
            "EXIF:Make",
            "XMP-tiff:Make",
            "QuickTime:Make",
            "Make",
        ],
    )
    .and_then(|s| clean_bounded_text(s, 100));

    let camera_model = lookup_str(
        item,
        &[
            "IFD0:Model",
            "EXIF:Model",
            "XMP-tiff:Model",
            "QuickTime:Model",
            "Model",
        ],
    )
    .and_then(|s| clean_bounded_text(s, 100));

    let lens_model = lookup_str(
        item,
        &[
            "ExifIFD:LensModel",
            "EXIF:LensModel",
            "XMP-exif:LensModel",
            "XMP-exifEX:LensModel",
            "Composite:LensID",
            "LensModel",
        ],
    )
    .and_then(|s| clean_bounded_text(s, 100));

    // Exposure.
    let iso = lookup_i64(item, &["ExifIFD:ISO", "EXIF:ISO", "XMP-exif:ISO", "ISO"])
        .filter(|&v| (1..=10_000_000).contains(&v));

    let aperture = lookup_f64(
        item,
        &[
            "ExifIFD:FNumber",
            "Composite:Aperture",
            "EXIF:FNumber",
            "FNumber",
        ],
    )
    .filter(|&v| v.is_finite() && (0.5..=64.0).contains(&v));

    let shutter_speed = [
        "ExifIFD:ExposureTime",
        "Composite:ShutterSpeed",
        "EXIF:ExposureTime",
        "ExposureTime",
    ]
    .into_iter()
    .find_map(|key| match item.get(key) {
        Some(Value::String(s)) => clean_bounded_text(s, 20),
        Some(Value::Number(n)) => clean_bounded_text(&n.to_string(), 20),
        _ => None,
    });

    let focal_length = lookup_f64(
        item,
        &[
            "ExifIFD:FocalLength",
            "EXIF:FocalLength",
            "XMP-exif:FocalLength",
            "FocalLength",
        ],
    )
    .filter(|&v| v.is_finite() && v > 0.0 && v <= 10_000.0);

    let gps = normalize_gps(item);

    // Caption: EXIF ImageDescription -> IPTC Caption-Abstract -> XMP dc:Description (max 500 chars).
    let caption = lookup_str(
        item,
        &[
            "IFD0:ImageDescription",
            "EXIF:ImageDescription",
            "ImageDescription",
            "IPTC:Caption-Abstract",
            "Caption-Abstract",
            "XMP-dc:Description",
            "XMP:Description",
            "Description",
        ],
    )
    .and_then(|s| clean_bounded_text(s, 500));

    let extraction_status = if warning_present || (width.is_none() && !has_exif_date) {
        MetadataExtractionStatus::Partial
    } else {
        MetadataExtractionStatus::Success
    };

    let dump = cap_dump(split_dump_parts(item), MAX_DUMP_BYTES);

    NormalizedAssetMetadata {
        width,
        height,
        orientation,
        date_taken_ms,
        date_taken_source,
        date_taken_raw,
        tz_offset_min,
        camera_make,
        camera_model,
        lens_model,
        iso,
        aperture,
        shutter_speed,
        focal_length,
        latitude: gps.map(|g| g.0),
        longitude: gps.map(|g| g.1),
        caption,
        extraction_status,
        error_code: None,
        exif_json: dump.exif_json,
        iptc_json: dump.iptc_json,
        xmp_json: dump.xmp_json,
        truncated: dump.truncated,
    }
}

/// Returns the current UTC year from `SystemTime::now()` for normalizing EXIF/filename upper year bounds.
pub fn current_utc_year() -> i32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(1_767_225_600);
    let days = secs.div_euclid(86_400);
    // Civil from days (Howard Hinnant)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn civil_date_table_matches_known_epochs() {
        assert_eq!(days_from_civil(1970, 1, 1), Some(0));
        assert_eq!(days_from_civil(2000, 2, 29), Some(11_016));
        assert_eq!(days_from_civil(2024, 2, 29), Some(19_782));
        assert_eq!(days_from_civil(1900, 3, 1), Some(-25_508));
        assert_eq!(days_from_civil(1900, 2, 29), None);
        assert_eq!(days_from_civil(2100, 12, 31), Some(47_846));
        assert_eq!(days_from_civil(2024, 0, 1), None);
        assert_eq!(days_from_civil(2024, 13, 1), None);
        assert_eq!(days_from_civil(2024, 2, 30), None);
    }

    #[test]
    fn exif_date_priority_original_over_create() {
        let mut item = Map::new();
        item.insert("File:ImageWidth".into(), json!(640));
        item.insert("File:ImageHeight".into(), json!(480));
        item.insert(
            "ExifIFD:DateTimeOriginal".into(),
            json!("2024:03:14 10:15:30"),
        );
        item.insert("ExifIFD:CreateDate".into(), json!("2025:01:01 00:00:00"));
        item.insert("IFD0:ModifyDate".into(), json!("2025:02:02 00:00:00"));

        let res = normalize_exiftool_item(&item, "photo.jpg", 1_000, false, 2026);
        assert_eq!(res.date_taken_source, Some("exif_original"));
        assert_eq!(res.date_taken_raw.as_deref(), Some("2024:03:14 10:15:30"));
        assert_eq!(
            res.date_taken_ms,
            civil_datetime_to_utc_ms(2024, 3, 14, 10, 15, 30)
        );
    }

    #[test]
    fn exif_date_falls_back_to_create_when_original_invalid() {
        let mut item = Map::new();
        item.insert("File:ImageWidth".into(), json!(640));
        item.insert("File:ImageHeight".into(), json!(480));
        item.insert(
            "ExifIFD:DateTimeOriginal".into(),
            json!("2024:13:01 10:15:30"),
        );
        item.insert("ExifIFD:CreateDate".into(), json!("2024:05:20 08:30:00"));

        let res = normalize_exiftool_item(&item, "photo.jpg", 1_000, false, 2026);
        assert_eq!(res.date_taken_source, Some("exif_create"));
        assert_eq!(
            res.date_taken_ms,
            civil_datetime_to_utc_ms(2024, 5, 20, 8, 30, 0)
        );
    }

    #[test]
    fn exif_date_zero_is_rejected() {
        assert_eq!(parse_exif_date_time("0000:00:00 00:00:00", 2026), None);
        assert_eq!(parse_exif_date_time("   ", 2026), None);
        assert_eq!(parse_exif_date_time("2024:03:14 24:00:00", 2026), None);
    }

    #[test]
    fn exif_date_year_1800_rejected_1904_accepted() {
        assert_eq!(parse_exif_date_time("1800:01:01 12:00:00", 2026), None);
        assert_eq!(parse_exif_date_time("2028:01:01 12:00:00", 2026), None);
        assert!(parse_exif_date_time("1904:01:01 12:00:00", 2026).is_some());
    }

    #[test]
    fn exif_date_with_offset_sets_tz_offset() {
        let mut item = Map::new();
        item.insert(
            "ExifIFD:DateTimeOriginal".into(),
            json!("2024:06:15 22:10:00"),
        );
        item.insert("ExifIFD:OffsetTimeOriginal".into(), json!("+05:30"));

        let res = normalize_exiftool_item(&item, "photo.jpg", 1_000, false, 2026);
        assert_eq!(res.tz_offset_min, Some(330));
        // D58: date_taken_ms stays wall-clock as written in the file, read as UTC.
        assert_eq!(
            res.date_taken_ms,
            civil_datetime_to_utc_ms(2024, 6, 15, 22, 10, 0)
        );
    }

    #[test]
    fn exif_date_without_offset_leaves_tz_null() {
        let mut item = Map::new();
        item.insert(
            "ExifIFD:DateTimeOriginal".into(),
            json!("2024:06:15 22:10:00"),
        );

        let res = normalize_exiftool_item(&item, "photo.jpg", 1_000, false, 2026);
        assert_eq!(res.tz_offset_min, None);
    }

    #[test]
    fn date_falls_back_to_filename_then_mtime() {
        let empty = Map::new();
        let from_name =
            normalize_exiftool_item(&empty, "IMG_20240314_101530.jpg", 99_999, false, 2026);
        assert_eq!(from_name.date_taken_source, Some("filename"));
        assert_eq!(
            from_name.date_taken_ms,
            civil_datetime_to_utc_ms(2024, 3, 14, 10, 15, 30)
        );

        let from_mtime = normalize_exiftool_item(&empty, "vacation.jpg", 99_999, false, 2026);
        assert_eq!(from_mtime.date_taken_source, Some("file_mtime"));
        assert_eq!(from_mtime.date_taken_ms, Some(99_999));
        assert_eq!(from_mtime.date_taken_raw, None);
    }

    #[test]
    fn filename_date_img_underscore() {
        let (ms, _) = parse_filename_date("IMG_20240314_101530.jpg", 2026).expect("IMG_");
        assert_eq!(
            ms,
            civil_datetime_to_utc_ms(2024, 3, 14, 10, 15, 30).unwrap()
        );

        let (ms_dash, _) = parse_filename_date("2024-03-14-10-15-30.jpg", 2026).expect("dashed");
        assert_eq!(ms_dash, ms);

        let (ms_compact, _) = parse_filename_date("20240314101530.jpg", 2026).expect("compact");
        assert_eq!(ms_compact, ms);
    }

    #[test]
    fn filename_date_pixel_with_millis() {
        let (ms, _) = parse_filename_date("PXL_20240314_101530123.jpg", 2026).expect("PXL_");
        assert_eq!(
            ms,
            civil_datetime_to_utc_ms(2024, 3, 14, 10, 15, 30).unwrap()
        );
    }

    #[test]
    fn filename_date_screenshot_mac_style() {
        let (ms1, _) =
            parse_filename_date("Screenshot 2024-03-14 at 10.15.30.png", 2026).expect("mac shot");
        assert_eq!(
            ms1,
            civil_datetime_to_utc_ms(2024, 3, 14, 10, 15, 30).unwrap()
        );

        let (ms2, _) = parse_filename_date("Screenshot_2024-03-14-10-15-30.png", 2026)
            .expect("underscore shot");
        assert_eq!(ms2, ms1);

        let (ms3, _) = parse_filename_date("WhatsApp Image 2024-03-14 at 10.15.30.jpeg", 2026)
            .expect("whatsapp with time");
        assert_eq!(ms3, ms1);
    }

    #[test]
    fn filename_date_whatsapp_date_only() {
        let (ms, _) = parse_filename_date("IMG-20240314-WA0001.jpg", 2026).expect("WA date only");
        assert_eq!(ms, civil_datetime_to_utc_ms(2024, 3, 14, 0, 0, 0).unwrap());
    }

    #[test]
    fn filename_date_rejects_invalid_calendar_date() {
        assert_eq!(parse_filename_date("IMG_20240230_101530.jpg", 2026), None);
        assert_eq!(parse_filename_date("IMG_20230229_101530.jpg", 2026), None);
        assert_eq!(parse_filename_date("IMG_20241301_101530.jpg", 2026), None);
        assert_eq!(parse_filename_date("IMG_123456789012.jpg", 2026), None);
    }

    #[test]
    fn gps_south_and_west_are_negative() {
        // Shape 1: GPS group unsigned + Ref
        let mut gps_ref_item = Map::new();
        gps_ref_item.insert("GPS:GPSLatitude".into(), json!(33.8688));
        gps_ref_item.insert("GPS:GPSLatitudeRef".into(), json!("S"));
        gps_ref_item.insert("GPS:GPSLongitude".into(), json!(123.1207));
        gps_ref_item.insert("GPS:GPSLongitudeRef".into(), json!("W"));
        assert_eq!(normalize_gps(&gps_ref_item), Some((-33.8688, -123.1207)));

        // Shape 2: Composite signed numbers
        let mut comp_item = Map::new();
        comp_item.insert("Composite:GPSLatitude".into(), json!(-33.8688));
        comp_item.insert("Composite:GPSLongitude".into(), json!(-123.1207));
        assert_eq!(normalize_gps(&comp_item), Some((-33.8688, -123.1207)));
    }

    #[test]
    fn gps_zero_zero_is_absent() {
        let mut item = Map::new();
        item.insert("Composite:GPSLatitude".into(), json!(0.0));
        item.insert("Composite:GPSLongitude".into(), json!(0.0));
        assert_eq!(normalize_gps(&item), None);
    }

    #[test]
    fn gps_out_of_range_is_absent() {
        let mut lat_bad = Map::new();
        lat_bad.insert("Composite:GPSLatitude".into(), json!(90.1));
        lat_bad.insert("Composite:GPSLongitude".into(), json!(10.0));
        assert_eq!(normalize_gps(&lat_bad), None);

        let mut lon_bad = Map::new();
        lon_bad.insert("Composite:GPSLatitude".into(), json!(10.0));
        lon_bad.insert("Composite:GPSLongitude".into(), json!(-180.5));
        assert_eq!(normalize_gps(&lon_bad), None);
    }

    #[test]
    fn gps_only_one_coordinate_is_absent() {
        let mut item = Map::new();
        item.insert("Composite:GPSLatitude".into(), json!(28.6139));
        assert_eq!(normalize_gps(&item), None);
    }

    #[test]
    fn exposure_values_out_of_range_become_null() {
        let mut item = Map::new();
        item.insert("ExifIFD:ISO".into(), json!(0));
        item.insert("ExifIFD:FNumber".into(), json!(0.2));
        item.insert("ExifIFD:FocalLength".into(), json!(0.0));
        item.insert("ExifIFD:ExposureTime".into(), json!("1/250"));

        let res = normalize_exiftool_item(&item, "p.jpg", 1_000, false, 2026);
        assert_eq!(res.iso, None);
        assert_eq!(res.aperture, None);
        assert_eq!(res.focal_length, None);
        assert_eq!(res.shutter_speed.as_deref(), Some("1/250"));

        let mut over = Map::new();
        over.insert("ExifIFD:ISO".into(), json!(10_000_001));
        over.insert("ExifIFD:FNumber".into(), json!(99.0));
        over.insert("ExifIFD:FocalLength".into(), json!(10_001.0));
        let res_over = normalize_exiftool_item(&over, "p.jpg", 1_000, false, 2026);
        assert_eq!(res_over.iso, None);
        assert_eq!(res_over.aperture, None);
        assert_eq!(res_over.focal_length, None);
    }

    #[test]
    fn orientation_outside_1_to_8_is_null() {
        for bad in [0, 9, -1] {
            let mut item = Map::new();
            item.insert("IFD0:Orientation".into(), json!(bad));
            let res = normalize_exiftool_item(&item, "p.jpg", 1_000, false, 2026);
            assert_eq!(res.orientation, None);
        }
        let mut ok_item = Map::new();
        ok_item.insert("IFD0:Orientation".into(), json!(6));
        let res_ok = normalize_exiftool_item(&ok_item, "p.jpg", 1_000, false, 2026);
        assert_eq!(res_ok.orientation, Some(6));
    }

    #[test]
    fn caption_prefers_image_description_then_iptc_then_xmp() {
        let mut all = Map::new();
        all.insert("IFD0:ImageDescription".into(), json!("  EXIF caption \n "));
        all.insert("IPTC:Caption-Abstract".into(), json!("IPTC caption"));
        all.insert("XMP-dc:Description".into(), json!("XMP caption"));
        assert_eq!(
            normalize_exiftool_item(&all, "p.jpg", 1_000, false, 2026)
                .caption
                .as_deref(),
            Some("EXIF caption")
        );

        all.remove("IFD0:ImageDescription");
        assert_eq!(
            normalize_exiftool_item(&all, "p.jpg", 1_000, false, 2026)
                .caption
                .as_deref(),
            Some("IPTC caption")
        );

        all.remove("IPTC:Caption-Abstract");
        assert_eq!(
            normalize_exiftool_item(&all, "p.jpg", 1_000, false, 2026)
                .caption
                .as_deref(),
            Some("XMP caption")
        );
    }

    #[test]
    fn dump_never_contains_the_path() {
        let token = "UNIQUE_SECRET_FOLDER_TOKEN_84729";
        let mut item = Map::new();
        item.insert(
            "SourceFile".into(),
            json!(format!("/Users/alice/{token}/private_photo.jpg")),
        );
        item.insert("System:FileName".into(), json!("private_photo.jpg"));
        item.insert(
            "System:Directory".into(),
            json!(format!("/Users/alice/{token}")),
        );
        item.insert("System:FileSize".into(), json!(12345));
        item.insert("IFD0:Make".into(), json!("PhotoCorp"));
        item.insert("IPTC:Keywords".into(), json!(["nature"]));
        item.insert("XMP-dc:Title".into(), json!("Sunset"));

        let capped = cap_dump(split_dump_parts(&item), MAX_DUMP_BYTES);
        for dump_text in [&capped.exif_json, &capped.iptc_json, &capped.xmp_json]
            .into_iter()
            .flatten()
        {
            assert!(!dump_text.contains(token));
            assert!(!dump_text.contains("private_photo.jpg"));
            assert!(!dump_text.contains("SourceFile"));
            assert!(!dump_text.contains("System:"));
        }
    }

    #[test]
    fn dump_over_cap_is_truncated_and_flagged() {
        let mut item = Map::new();
        item.insert("IFD0:Make".into(), json!("SmallKeep"));
        item.insert(
            "XMP-x:HugePacket".into(),
            json!("A".repeat(MAX_DUMP_BYTES + 4096)),
        );

        let capped = cap_dump(split_dump_parts(&item), MAX_DUMP_BYTES);
        assert!(capped.truncated);
        let total_len = capped.exif_json.as_ref().map_or(0, String::len)
            + capped.iptc_json.as_ref().map_or(0, String::len)
            + capped.xmp_json.as_ref().map_or(0, String::len);
        assert!(total_len <= MAX_DUMP_BYTES);
        assert!(capped
            .exif_json
            .as_deref()
            .is_some_and(|s| s.contains("SmallKeep")));
    }

    #[test]
    fn dump_under_cap_is_stored_whole() {
        let mut item = Map::new();
        item.insert("IFD0:Make".into(), json!("PhotoCorp"));
        item.insert("IPTC:Caption-Abstract".into(), json!("A normal caption"));
        item.insert("XMP-dc:Description".into(), json!("Desc"));

        let capped = cap_dump(split_dump_parts(&item), MAX_DUMP_BYTES);
        assert!(!capped.truncated);
        assert!(capped
            .exif_json
            .as_deref()
            .is_some_and(|s| s.contains("PhotoCorp")));
        assert!(capped
            .iptc_json
            .as_deref()
            .is_some_and(|s| s.contains("A normal caption")));
        assert!(capped
            .xmp_json
            .as_deref()
            .is_some_and(|s| s.contains("Desc")));
    }
}
