pub mod normalize;

pub use normalize::{
    cap_dump, current_utc_year, fallback_failed_metadata, normalize_exiftool_item,
    split_dump_parts, MetadataExtractionStatus, NormalizedAssetMetadata,
    EXIFTOOL_UNKNOWN_FILE_TYPE, MAX_DUMP_BYTES, METADATA_VERSION,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OUTPUT_BYTES: usize = 512 * 1024; // 512 KiB JSON stdout cap
const MAX_BATCH_OUTPUT_BYTES: usize = 16 * 1024 * 1024; // 16 MiB batch JSON stdout cap (TASK-3A A2)
const MAX_STDERR_BYTES: usize = 64 * 1024; // 64 KiB stderr buffer cap
pub const RAW_PREVIEW_TAGS: [&str; 3] = ["JpgFromRaw", "PreviewImage", "OtherImage"];
pub const MAX_RAW_PREVIEW_BYTES: usize = 64 * 1024 * 1024; // 64 MiB preview cap
pub const MIN_RAW_PREVIEW_BYTES: usize = 4096;

/// Metadata batch size chosen from `bench_exiftool_batch_sizes` on macOS:
/// smallest size in `[1, 10, 25, 50, 100]` reaching >= 90% of best throughput
/// (100 reached 586.40/s; 50 reached 474.70/s = 81.0% < 90%).
pub const METADATA_BATCH_SIZE: usize = 100;

/// Process-wide concurrency limit for spawned ExifTool processes (TASK-1G decision h).
/// `tokio::sync::Semaphore::acquire()` is cancel-safe: dropping a waiting future consumes no permit.
static EXIFTOOL_SEMAPHORE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// Builds the fixed ExifTool argument vector for the target OS (spec §3.3, TASK-1G decision e).
///
/// Never invokes a shell and never places file paths in CLI arguments (paths travel on stdin via `-@ -`).
/// `-api WindowsLongPath=1` is passed only on Windows (proven a no-op on macOS against fixtures).
pub fn exiftool_args_for_os(is_windows: bool) -> Vec<&'static str> {
    let mut args = vec![
        "-j",
        "-n",
        "-m",
        "-charset",
        "utf8",
        "-charset",
        "filename=utf8",
    ];
    if is_windows {
        args.push("-api");
        args.push("WindowsLongPath=1");
    }
    args.push("-@");
    args.push("-");
    args
}

/// Builds fixed ExifTool binary extraction args for one preview tag on stdin (`-@ -`).
/// Never includes `ThumbnailImage` and never passes paths in CLI args (TASK-2B D u/v).
pub fn raw_preview_args_for_os(is_windows: bool, tag_flag: &str) -> Vec<&str> {
    let mut args = vec![
        "-b",
        "-m",
        "-charset",
        "utf8",
        "-charset",
        "filename=utf8",
        tag_flag,
    ];
    if is_windows {
        args.push("-api");
        args.push("WindowsLongPath=1");
    }
    args.push("-@");
    args.push("-");
    args
}

/// Validates minimum size and JPEG SOI marker (`0xFF 0xD8`) before writing to cache.
pub fn looks_like_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= MIN_RAW_PREVIEW_BYTES && bytes.starts_with(&[0xFF, 0xD8])
}

/// Evaluates `RAW_PREVIEW_TAGS` in priority order (`JpgFromRaw`, `PreviewImage`,
/// `OtherImage`) using `fetch_tag`, returning the first valid embedded JPEG preview.
/// Never queries `ThumbnailImage`.
pub async fn extract_raw_preview_with<F, Fut>(
    mut fetch_tag: F,
) -> Result<ExtractedRawPreview, RawPreviewError>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<Vec<u8>, RawPreviewError>>,
{
    for tag_name in RAW_PREVIEW_TAGS {
        let tag_flag = format!("-{tag_name}");
        let bytes = fetch_tag(tag_flag).await?;
        if looks_like_jpeg(&bytes) {
            return Ok(ExtractedRawPreview {
                tag: tag_name.to_string(),
                bytes,
            });
        }
    }
    Err(RawPreviewError::NoPreview)
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RawPreviewError {
    #[error("No embedded JPEG preview found in RAW file")]
    NoPreview,
    #[error("Embedded RAW preview exceeded 64 MB cap")]
    TooLarge,
    #[error("RAW preview extraction timed out")]
    Timeout,
    #[error("ExifTool executable is unavailable")]
    ExifToolUnavailable,
    #[error("RAW preview extraction failed")]
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedRawPreview {
    pub tag: String,
    pub bytes: Vec<u8>,
}

/// Abstract seam for extracting an embedded JPEG preview from a RAW image (TASK-2B D).
pub trait RawPreviewExtractor: Send + Sync {
    fn extract_raw_preview<'a>(
        &'a self,
        file_path: &'a Path,
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<ExtractedRawPreview, RawPreviewError>> + Send + 'a>>;
}

/// Default `RawPreviewExtractor` resolving ExifTool via `ExifToolAdapter::new()`.
pub struct SystemRawPreviewExtractor;

impl RawPreviewExtractor for SystemRawPreviewExtractor {
    fn extract_raw_preview<'a>(
        &'a self,
        file_path: &'a Path,
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<ExtractedRawPreview, RawPreviewError>> + Send + 'a>>
    {
        Box::pin(async move {
            let adapter = match ExifToolAdapter::new() {
                Ok(a) => a,
                Err(MetadataError::ExecutableNotFound) => {
                    return Err(RawPreviewError::ExifToolUnavailable)
                }
                Err(_) => return Err(RawPreviewError::Failed),
            };
            adapter.extract_raw_preview(file_path, timeout).await
        })
    }
}

/// Builds the fixed ExifTool argument vector for batch metadata extraction with `-G1` grouped keys.
pub fn exiftool_batch_args_for_os(is_windows: bool) -> Vec<&'static str> {
    let mut args = vec![
        "-j",
        "-n",
        "-m",
        "-G1",
        "-charset",
        "utf8",
        "-charset",
        "filename=utf8",
    ];
    if is_windows {
        args.push("-api");
        args.push("WindowsLongPath=1");
    }
    args.push("-@");
    args.push("-");
    args
}

/// Builds the fixed ExifTool batch argument vector for the current OS.
pub fn exiftool_batch_args() -> Vec<&'static str> {
    exiftool_batch_args_for_os(cfg!(windows))
}

/// Pure batch timeout function: base 5 s plus 250 ms per file, always at least `DEFAULT_TIMEOUT`.
pub fn batch_timeout(n: usize) -> Duration {
    DEFAULT_TIMEOUT + Duration::from_millis(250 * (n as u64))
}

/// Pure batch output cap: per-file cap (`512 KiB`) * `n.max(1)`, clamped at `16 MiB`.
pub fn batch_output_cap(n: usize) -> usize {
    MAX_OUTPUT_BYTES
        .saturating_mul(n.max(1))
        .min(MAX_BATCH_OUTPUT_BYTES)
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BatchError {
    #[error("ExifTool executable is unavailable")]
    ExecutableNotFound,
    #[error("ExifTool batch timed out")]
    Timeout,
    #[error("ExifTool batch output exceeded cap")]
    OutputTooLarge,
    #[error("ExifTool batch process failed")]
    Crashed,
    #[error("ExifTool batch returned invalid output")]
    InvalidOutput,
}

impl BatchError {
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::ExecutableNotFound => "exiftool_unavailable",
            Self::Timeout => "timeout",
            Self::OutputTooLarge => "output_too_large",
            Self::Crashed => "exiftool_crashed",
            Self::InvalidOutput => "invalid_output",
        }
    }
}

pub type BatchExtractFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>>;

/// Abstract seam for batch ExifTool JSON extraction (`-j -n -m -G1`), enabling deterministic
/// bisection and permit-budget tests (TASK-3A A2).
pub trait BatchExtractor: Send + Sync {
    fn extract_batch<'a>(
        &'a self,
        paths: &'a [PathBuf],
        timeout: Duration,
        max_output_bytes: usize,
    ) -> BatchExtractFuture<'a>;
}

/// Production `BatchExtractor` resolving ExifTool via `ExifToolAdapter::new()`.
pub struct SystemBatchExtractor;

impl BatchExtractor for SystemBatchExtractor {
    fn extract_batch<'a>(
        &'a self,
        paths: &'a [PathBuf],
        timeout: Duration,
        max_output_bytes: usize,
    ) -> BatchExtractFuture<'a> {
        Box::pin(async move {
            let adapter = match ExifToolAdapter::new() {
                Ok(a) => a,
                Err(MetadataError::ExecutableNotFound) => {
                    return Err(BatchError::ExecutableNotFound)
                }
                Err(_) => return Err(BatchError::Crashed),
            };
            adapter
                .extract_metadata_batch(paths, Some(timeout), Some(max_output_bytes))
                .await
        })
    }
}

/// Runs `extractor` on `paths`, splitting any failed or item-count-mismatched batch in two
/// recursively down to single files (TASK-3A A2). Environmental `ExecutableNotFound` aborts
/// immediately without splitting or marking individual files failed.
pub async fn extract_batch_with_bisection(
    extractor: &dyn BatchExtractor,
    paths: &[PathBuf],
) -> Result<Vec<Result<Map<String, Value>, &'static str>>, BatchError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }

    // Iterative stack avoids async-recursion boxing overhead while preserving left-to-right order.
    let mut results: Vec<Option<Result<Map<String, Value>, &'static str>>> =
        vec![None; paths.len()];
    let mut stack: Vec<(usize, usize)> = vec![(0, paths.len())];

    while let Some((start, end)) = stack.pop() {
        let slice = &paths[start..end];
        let timeout = batch_timeout(slice.len());
        let cap = batch_output_cap(slice.len());

        match extractor.extract_batch(slice, timeout, cap).await {
            Ok(items) if items.len() == slice.len() => {
                // Match strictly by position (TASK-3A A2).
                for (offset, item) in items.into_iter().enumerate() {
                    results[start + offset] = Some(Ok(item));
                }
            }
            Err(BatchError::ExecutableNotFound) => {
                return Err(BatchError::ExecutableNotFound);
            }
            Ok(_) => {
                // Item count mismatch: treat batch as failed and split; single file gets invalid_output.
                if slice.len() == 1 {
                    results[start] = Some(Err("invalid_output"));
                } else {
                    let mid = start + slice.len() / 2;
                    stack.push((mid, end));
                    stack.push((start, mid));
                }
            }
            Err(err) => {
                if slice.len() == 1 {
                    results[start] = Some(Err(err.error_code()));
                } else {
                    let mid = start + slice.len() / 2;
                    stack.push((mid, end));
                    stack.push((start, mid));
                }
            }
        }
    }

    Ok(results
        .into_iter()
        .map(|opt| opt.unwrap_or(Err("invalid_output")))
        .collect())
}

/// Builds the fixed ExifTool argument vector for the current OS.
pub fn exiftool_args() -> Vec<&'static str> {
    exiftool_args_for_os(cfg!(windows))
}

#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("ExifTool executable was not found")]
    ExecutableNotFound,
    #[error("Input path must be absolute")]
    NonAbsolutePath,
    #[error("Input file was not found")]
    FileNotFound,
    #[error("ExifTool command timed out after {0:?}")]
    Timeout(Duration),
    #[error("ExifTool output exceeded maximum size limit of {0} bytes")]
    OutputSizeExceeded(usize),
    #[error("ExifTool execution failed with exit status {code:?}")]
    ExecutionFailed { code: Option<i32> },
    #[error("ExifTool returned non-UTF-8 output")]
    InvalidUtf8,
    #[error("Failed to parse ExifTool JSON output")]
    ParseError,
    #[error("I/O error during ExifTool execution: {0:?}")]
    Io(std::io::ErrorKind),
}

impl From<std::io::Error> for MetadataError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.kind())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtractionStatus {
    Success,
    Partial,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedMetadata {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<u32>,
    pub date_taken: Option<String>,
    pub date_taken_status: ExtractionStatus,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawExifItem {
    #[serde(rename = "ImageWidth")]
    image_width: Option<u32>,
    #[serde(rename = "ImageHeight")]
    image_height: Option<u32>,
    #[serde(rename = "Orientation")]
    orientation: Option<u32>,
    #[serde(rename = "Make")]
    make: Option<String>,
    #[serde(rename = "Model")]
    model: Option<String>,
    #[serde(rename = "DateTimeOriginal")]
    date_time_original: Option<String>,
    #[serde(rename = "CreateDate")]
    create_date: Option<String>,
    #[serde(rename = "ModifyDate")]
    modify_date: Option<String>,
    #[serde(rename = "Error")]
    error: Option<String>,
}

pub struct ExifToolAdapter {
    executable_path: PathBuf,
    #[cfg(test)]
    last_child_pid: Option<std::sync::Arc<std::sync::Mutex<Option<u32>>>>,
}

impl ExifToolAdapter {
    pub fn new() -> Result<Self, MetadataError> {
        // Locate exiftool in PATH or Homebrew/system paths
        let exe = which_exiftool().ok_or(MetadataError::ExecutableNotFound)?;
        Ok(Self {
            executable_path: exe,
            #[cfg(test)]
            last_child_pid: None,
        })
    }

    pub fn with_executable(path: PathBuf) -> Self {
        Self {
            executable_path: path,
            #[cfg(test)]
            last_child_pid: None,
        }
    }

    #[cfg(test)]
    pub fn with_pid_recorder(
        path: PathBuf,
        recorder: std::sync::Arc<std::sync::Mutex<Option<u32>>>,
    ) -> Self {
        Self {
            executable_path: path,
            last_child_pid: Some(recorder),
        }
    }

    fn format_exec_failure_log(code: Option<i32>, stderr_bytes_len: usize) -> String {
        format!("exiftool execution failed (status={code:?}, stderr_bytes={stderr_bytes_len})")
    }

    /// Extract metadata for a single file using ExifTool invoked WITHOUT A SHELL.
    /// Strictly passes arguments as an array to `tokio::process::Command`, enforces
    /// a process-wide concurrency limit of 2, drains stderr concurrently into a
    /// 64 KiB capped buffer, and bounds spawn-to-exit under one overall timeout.
    pub async fn extract_metadata(
        &self,
        file_path: &Path,
        timeout_duration: Option<Duration>,
    ) -> Result<NormalizedMetadata, MetadataError> {
        let timeout = timeout_duration.unwrap_or(DEFAULT_TIMEOUT);
        let (status, stdout_bytes, stderr_bytes) = self
            .run_exiftool_command(&exiftool_args(), file_path, timeout, MAX_OUTPUT_BYTES)
            .await?;

        if !status.success() && stdout_bytes.is_empty() {
            if !stderr_bytes.is_empty() {
                // Log only exit code and byte length; stderr may carry paths or sensitive fields.
                eprintln!(
                    "{}",
                    Self::format_exec_failure_log(status.code(), stderr_bytes.len())
                );
            }
            return Err(MetadataError::ExecutionFailed {
                code: status.code(),
            });
        }

        self.parse_json_output(&stdout_bytes)
    }

    /// Extracts grouped (`-G1`) JSON metadata for a batch of files using ExifTool WITHOUT A SHELL.
    pub async fn extract_metadata_batch(
        &self,
        file_paths: &[PathBuf],
        timeout_duration: Option<Duration>,
        max_output_bytes: Option<usize>,
    ) -> Result<Vec<Map<String, Value>>, BatchError> {
        if file_paths.is_empty() {
            return Ok(Vec::new());
        }
        let path_refs: Vec<&Path> = file_paths.iter().map(PathBuf::as_path).collect();
        let timeout = timeout_duration.unwrap_or_else(|| batch_timeout(file_paths.len()));
        let cap = max_output_bytes.unwrap_or_else(|| batch_output_cap(file_paths.len()));

        let (status, stdout_bytes, _stderr_bytes) = match self
            .run_exiftool_command_paths(&exiftool_batch_args(), &path_refs, timeout, cap)
            .await
        {
            Ok(res) => res,
            Err(MetadataError::ExecutableNotFound) => return Err(BatchError::ExecutableNotFound),
            Err(MetadataError::Io(std::io::ErrorKind::NotFound)) => {
                return Err(BatchError::ExecutableNotFound)
            }
            Err(MetadataError::Timeout(_)) => return Err(BatchError::Timeout),
            Err(MetadataError::OutputSizeExceeded(_)) => return Err(BatchError::OutputTooLarge),
            Err(MetadataError::NonAbsolutePath) => return Err(BatchError::InvalidOutput),
            Err(_) => return Err(BatchError::Crashed),
        };

        if !status.success() && stdout_bytes.is_empty() {
            return Err(BatchError::Crashed);
        }

        let json_str = std::str::from_utf8(&stdout_bytes).map_err(|_| BatchError::InvalidOutput)?;
        let items: Vec<Map<String, Value>> =
            serde_json::from_str(json_str).map_err(|_| BatchError::InvalidOutput)?;
        Ok(items)
    }

    /// Extracts the first valid embedded JPEG preview in tag priority order:
    /// `JpgFromRaw` -> `PreviewImage` -> `OtherImage` (never `ThumbnailImage`).
    pub async fn extract_raw_preview(
        &self,
        file_path: &Path,
        timeout: Duration,
    ) -> Result<ExtractedRawPreview, RawPreviewError> {
        let deadline = tokio::time::Instant::now() + timeout;

        extract_raw_preview_with(|tag_flag| async move {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(RawPreviewError::Timeout);
            }

            let args = raw_preview_args_for_os(cfg!(windows), &tag_flag);
            match self
                .run_exiftool_command(&args, file_path, remaining, MAX_RAW_PREVIEW_BYTES)
                .await
            {
                Ok((_status, stdout_bytes, _stderr)) => Ok(stdout_bytes),
                Err(MetadataError::ExecutableNotFound) => Err(RawPreviewError::ExifToolUnavailable),
                Err(MetadataError::Io(std::io::ErrorKind::NotFound)) => {
                    Err(RawPreviewError::ExifToolUnavailable)
                }
                Err(MetadataError::Timeout(_)) => Err(RawPreviewError::Timeout),
                Err(MetadataError::OutputSizeExceeded(_)) => Err(RawPreviewError::TooLarge),
                Err(_) => Err(RawPreviewError::Failed),
            }
        })
        .await
    }

    async fn run_exiftool_command(
        &self,
        args: &[&str],
        file_path: &Path,
        timeout: Duration,
        max_stdout_bytes: usize,
    ) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), MetadataError> {
        if !file_path.is_absolute() {
            return Err(MetadataError::NonAbsolutePath);
        }
        if !file_path.exists() {
            return Err(MetadataError::FileNotFound);
        }
        self.run_exiftool_command_paths(args, &[file_path], timeout, max_stdout_bytes)
            .await
    }

    async fn run_exiftool_command_paths(
        &self,
        args: &[&str],
        file_paths: &[&Path],
        timeout: Duration,
        max_stdout_bytes: usize,
    ) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), MetadataError> {
        if file_paths.is_empty() {
            return Err(MetadataError::NonAbsolutePath);
        }
        for file_path in file_paths {
            if !file_path.is_absolute() {
                return Err(MetadataError::NonAbsolutePath);
            }
        }

        // Acquire process-wide concurrency permit before spawning (cancel-safe).
        let _permit = EXIFTOOL_SEMAPHORE
            .acquire()
            .await
            .map_err(|_| MetadataError::ExecutionFailed { code: None })?;

        // Invoked directly without any shell wrapper (no sh, bash, cmd, powershell).
        // Paths travel over stdin via `-@ -` to avoid Windows CLI encoding limits.
        let mut child = Command::new(&self.executable_path)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(MetadataError::from)?;

        #[cfg(test)]
        if let Some(ref recorder) = self.last_child_pid {
            let mut guard = match recorder.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *guard = child.id();
        }

        let mut stdin = child
            .stdin
            .take()
            .ok_or(MetadataError::ExecutionFailed { code: None })?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or(MetadataError::ExecutionFailed { code: None })?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or(MetadataError::ExecutionFailed { code: None })?;

        let mut path_bytes = Vec::new();
        for file_path in file_paths {
            path_bytes.extend_from_slice(file_path.to_string_lossy().as_bytes());
            path_bytes.push(b'\n');
        }

        // One overall deadline covers stdin write, concurrent stdout/stderr drain, and child exit.
        let io_and_wait = async {
            let write_stdin = async move {
                if let Err(err) = stdin.write_all(&path_bytes).await {
                    // Ignore BrokenPipe if child exited before reading stdin; exit status reports failure.
                    if err.kind() != std::io::ErrorKind::BrokenPipe {
                        return Err(MetadataError::from(err));
                    }
                }
                let _ = stdin.shutdown().await;
                drop(stdin);
                Ok::<(), MetadataError>(())
            };

            let read_stdout = async {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let bytes_read = stdout.read(&mut chunk).await?;
                    if bytes_read == 0 {
                        break;
                    }
                    if buffer.len() + bytes_read > max_stdout_bytes {
                        return Err(MetadataError::OutputSizeExceeded(max_stdout_bytes));
                    }
                    buffer.extend_from_slice(&chunk[..bytes_read]);
                }
                Ok::<Vec<u8>, MetadataError>(buffer)
            };

            let drain_stderr = async {
                let mut kept = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    let bytes_read = stderr.read(&mut chunk).await?;
                    if bytes_read == 0 {
                        break;
                    }
                    // Keep at most MAX_STDERR_BYTES; continue draining the rest so child never blocks.
                    let remaining = MAX_STDERR_BYTES.saturating_sub(kept.len());
                    if remaining > 0 {
                        let to_copy = remaining.min(bytes_read);
                        kept.extend_from_slice(&chunk[..to_copy]);
                    }
                }
                Ok::<Vec<u8>, MetadataError>(kept)
            };

            let (_, stdout_bytes, stderr_bytes) =
                tokio::try_join!(write_stdin, read_stdout, drain_stderr)?;

            let status = child.wait().await.map_err(MetadataError::from)?;
            Ok::<(std::process::ExitStatus, Vec<u8>, Vec<u8>), MetadataError>((
                status,
                stdout_bytes,
                stderr_bytes,
            ))
        };

        match tokio::time::timeout(timeout, io_and_wait).await {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(e)) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                Err(e)
            }
            Err(_) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                Err(MetadataError::Timeout(timeout))
            }
        }
    }

    pub fn parse_json_output(
        &self,
        json_bytes: &[u8],
    ) -> Result<NormalizedMetadata, MetadataError> {
        // Non-UTF-8 output must fail explicitly rather than using lossy conversion (decision g).
        let json_str = std::str::from_utf8(json_bytes).map_err(|_| MetadataError::InvalidUtf8)?;

        let items: Vec<RawExifItem> = serde_json::from_str(json_str).map_err(|e| {
            eprintln!("exiftool JSON decode error: {e}");
            MetadataError::ParseError
        })?;

        let first = items.into_iter().next().ok_or(MetadataError::ParseError)?;

        if let Some(err) = first.error {
            // ExifTool item Error field may include file path; log internally, never expose via MetadataError.
            eprintln!("exiftool reported item error ({} bytes)", err.len());
            return Err(MetadataError::ParseError);
        }

        // Determine date taken according to priority (spec §7.3):
        // DateTimeOriginal -> CreateDate -> ModifyDate
        let (date_taken, date_taken_status) = if let Some(dto) = first.date_time_original {
            (Some(dto), ExtractionStatus::Success)
        } else if let Some(cd) = first.create_date {
            (Some(cd), ExtractionStatus::Partial)
        } else if let Some(md) = first.modify_date {
            (Some(md), ExtractionStatus::Partial)
        } else {
            (None, ExtractionStatus::Failed)
        };

        Ok(NormalizedMetadata {
            width: first.image_width,
            height: first.image_height,
            orientation: first.orientation,
            date_taken,
            date_taken_status,
            camera_make: first.make,
            camera_model: first.model,
        })
    }
}

/// Attempts to locate a hermetic bundled ExifTool from application resources.
pub fn find_bundled_exiftool() -> Option<PathBuf> {
    // 1. Explicit override environment variable (used by tests / custom deployment)
    if let Ok(override_dir) = std::env::var("PHOTOS_RESOURCES_DIR") {
        let base = PathBuf::from(override_dir);
        for rel in [
            "exiftool/exiftool",
            "exiftool/exiftool.exe",
            "resources/exiftool/exiftool",
            "resources/exiftool/exiftool.exe",
        ] {
            let candidate = base.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 2. Relative to current running executable
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            // macOS .app bundle structure:
            //   Contents/MacOS/<exe>
            //   Contents/Resources/resources/exiftool/exiftool or Contents/Resources/exiftool/exiftool
            if let Some(contents_dir) = parent.parent() {
                let resources = contents_dir.join("Resources");
                for rel in [
                    "resources/exiftool/exiftool",
                    "exiftool/exiftool",
                    "resources/exiftool/exiftool.exe",
                    "exiftool/exiftool.exe",
                ] {
                    let candidate = resources.join(rel);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }

            // Windows / Linux flat bundle structure (resources adjacent to executable)
            for rel in [
                "resources/exiftool/exiftool.exe",
                "resources/exiftool/exiftool",
                "exiftool/exiftool.exe",
                "exiftool/exiftool",
            ] {
                let candidate = parent.join(rel);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    // 3. Staged resources relative to CARGO_MANIFEST_DIR (for dev/test runners)
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let base = PathBuf::from(manifest_dir)
            .join("resources")
            .join("exiftool");
        for file in ["exiftool", "exiftool.exe"] {
            let candidate = base.join(file);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Locates the ExifTool executable.
/// In production release builds, this strictly resolves the bundled ExifTool.
/// In debug/development mode or when `PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL` is set,
/// it falls back to system PATH and standard developer locations.
pub fn which_exiftool() -> Option<PathBuf> {
    // 1. Always prioritize hermetic bundled resource
    if let Some(bundled) = find_bundled_exiftool() {
        return Some(bundled);
    }

    // 2. Dev-only fallback: only in debug builds or when explicitly allowed via dev environment variable
    let allow_system =
        cfg!(debug_assertions) || std::env::var("PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL").is_ok();

    if allow_system {
        // Check system PATH
        if let Ok(path_var) = std::env::var("PATH") {
            for entry in std::env::split_paths(&path_var) {
                let candidate = entry.join("exiftool");
                if candidate.is_file() {
                    return Some(candidate);
                }
                #[cfg(windows)]
                {
                    let candidate_exe = entry.join("exiftool.exe");
                    if candidate_exe.is_file() {
                        return Some(candidate_exe);
                    }
                }
            }
        }

        // Standard local development paths (e.g. Homebrew on macOS)
        for candidate in [
            "/opt/homebrew/bin/exiftool",
            "/usr/local/bin/exiftool",
            "/usr/bin/exiftool",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    #[cfg(windows)]
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use tempfile::tempdir;

    fn fixtures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("tests")
            .join("fixtures")
            .join("generated")
            .canonicalize()
            .expect("canonicalize fixtures dir")
    }

    /// Compiles a standalone single-process native executable using `rustc` inside `dir`.
    /// Works identically on Unix and Windows without `cmd.exe`, shells, or grandchild processes.
    fn compile_native_fake(dir: &Path, name: &str, source: &str) -> PathBuf {
        let src_path = dir.join(format!("{name}.rs"));
        let exe_path = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&src_path, source).expect("write fake rs source");

        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let output = std::process::Command::new(rustc)
            .arg("--edition")
            .arg("2021")
            .arg("-C")
            .arg("debuginfo=0")
            .arg(&src_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .expect("invoke rustc for test fake");

        assert!(
            output.status.success(),
            "rustc failed to compile test fake: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        exe_path
    }

    #[test]
    fn exiftool_args_are_pinned() {
        let win_args = exiftool_args_for_os(true);
        assert_eq!(
            win_args,
            vec![
                "-j",
                "-n",
                "-m",
                "-charset",
                "utf8",
                "-charset",
                "filename=utf8",
                "-api",
                "WindowsLongPath=1",
                "-@",
                "-",
            ]
        );

        let unix_args = exiftool_args_for_os(false);
        assert_eq!(
            unix_args,
            vec![
                "-j",
                "-n",
                "-m",
                "-charset",
                "utf8",
                "-charset",
                "filename=utf8",
                "-@",
                "-",
            ]
        );

        for args in [&win_args, &unix_args] {
            assert!(args.contains(&"-m"), "must pass -m to ignore minor errors");
            assert!(!args.iter().any(|a| a.contains("sh") || a.contains("cmd")));
        }

        assert_eq!(exiftool_args(), exiftool_args_for_os(cfg!(windows)));
    }

    #[tokio::test]
    async fn stderr_flood_does_not_block_or_masquerade_as_timeout() {
        let temp_dir = tempdir().expect("tempdir");
        let fake_src = r##"
use std::io::{Read, Write};

fn main() {
    let mut stdin_buf = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin_buf);
    let mut err = std::io::stderr().lock();
    let block = vec![b'E'; 8192];
    // Write 512 KiB to stderr (far above typical 64 KiB OS pipe buffers and the 64 KiB cap)
    for _ in 0..64 {
        err.write_all(&block).expect("write stderr");
    }
    err.flush().expect("flush stderr");
    println!("{}", r#"[{"ImageWidth": 800, "ImageHeight": 600, "Orientation": 1}]"#);
}
"##;
        let fake_exe = compile_native_fake(temp_dir.path(), "fake_stderr_flood", fake_src);
        let dummy_input = temp_dir.path().join("photo.jpg");
        std::fs::write(&dummy_input, b"dummy").expect("write dummy");

        let adapter = ExifToolAdapter::with_executable(fake_exe);
        let meta = adapter
            .extract_metadata(&dummy_input, Some(Duration::from_secs(5)))
            .await
            .expect("stderr flood must not block or time out");

        assert_eq!(meta.width, Some(800));
        assert_eq!(meta.height, Some(600));
        assert_eq!(meta.orientation, Some(1));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn wait_after_stdout_close_is_inside_the_timeout() {
        use std::os::unix::fs::PermissionsExt;

        let temp_dir = tempdir().expect("tempdir");
        let script_path = temp_dir.path().join("fake_close_stdout_then_hang.sh");
        // Close stdout immediately so stdout reader sees EOF, then keep process alive.
        std::fs::write(&script_path, "#!/bin/sh\nexec 1>&-\nexec /bin/sleep 30\n")
            .expect("write script");
        let mut perms = std::fs::metadata(&script_path)
            .expect("metadata")
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).expect("set_permissions");

        let dummy_input = temp_dir.path().join("dummy.jpg");
        std::fs::write(&dummy_input, b"dummy").expect("write dummy");

        let adapter = ExifToolAdapter::with_executable(script_path);
        let started = Instant::now();
        let err = adapter
            .extract_metadata(&dummy_input, Some(Duration::from_millis(300)))
            .await
            .expect_err("must time out waiting for child exit after stdout closes");

        assert!(
            matches!(err, MetadataError::Timeout(_)),
            "expected Timeout, got: {err:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "wait after stdout close must be bounded by timeout, elapsed: {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn error_display_carries_no_stderr_or_path() {
        let temp_dir = tempdir().expect("tempdir");
        let secret_dir = temp_dir.path().join("secret_album_dir_999");
        std::fs::create_dir_all(&secret_dir).expect("create secret dir");
        let secret_file = secret_dir.join("private_family_photo_777.jpg");
        std::fs::write(&secret_file, b"dummy").expect("write secret file");

        // 1. NonAbsolutePath & FileNotFound must not leak path strings
        let rel_path = Path::new("secret_rel_folder/secret_photo.jpg");
        let adapter = ExifToolAdapter::with_executable(temp_dir.path().join("unused"));
        let non_abs = adapter
            .extract_metadata(rel_path, None)
            .await
            .expect_err("relative path must fail");
        assert!(!non_abs.to_string().contains("secret_rel_folder"));
        assert!(!non_abs.to_string().contains("secret_photo.jpg"));

        let missing = secret_dir.join("missing_secret_888.jpg");
        let not_found = adapter
            .extract_metadata(&missing, None)
            .await
            .expect_err("missing path must fail");
        assert!(!not_found.to_string().contains("secret_album_dir_999"));
        assert!(!not_found.to_string().contains("missing_secret_888.jpg"));

        // 2. Non-UTF-8 output must fail with InvalidUtf8, never lossy success
        let non_utf8_err = adapter
            .parse_json_output(b"\xff\xfe\xfd[{\"ImageWidth\": 10}]")
            .expect_err("non-UTF-8 output must be an error");
        assert!(matches!(non_utf8_err, MetadataError::InvalidUtf8));

        // 3. ParseError with ExifTool Error tag containing a path must not leak the path
        let json_with_path = br#"[{"Error": "File not found: /Users/alice/secret_album_dir_999/private_family_photo_777.jpg"}]"#;
        let parse_err = adapter
            .parse_json_output(json_with_path)
            .expect_err("error tag must fail");
        assert!(matches!(parse_err, MetadataError::ParseError));
        assert!(!parse_err.to_string().contains("secret_album_dir_999"));
        assert!(!parse_err.to_string().contains("private_family_photo_777"));

        // 4. Child failing with stderr text must not carry stderr in MetadataError Display
        let fake_fail_src = r#"
use std::io::Write;
fn main() {
    let mut err = std::io::stderr().lock();
    writeln!(err, "SECRET_STDERR_TOKEN_ABC /Users/alice/secret_album_dir_999/private.jpg").unwrap();
    std::process::exit(2);
}
"#;
        let fake_fail = compile_native_fake(temp_dir.path(), "fake_fail_stderr", fake_fail_src);
        let fail_adapter = ExifToolAdapter::with_executable(fake_fail);
        let exec_err = fail_adapter
            .extract_metadata(&secret_file, Some(Duration::from_secs(5)))
            .await
            .expect_err("non-zero exit with empty stdout must fail");
        assert!(matches!(
            exec_err,
            MetadataError::ExecutionFailed { code: Some(2) }
        ));
        let display = exec_err.to_string();
        assert!(!display.contains("SECRET_STDERR_TOKEN_ABC"));
        assert!(!display.contains("secret_album_dir_999"));
        assert!(!display.contains("private.jpg"));
    }

    #[tokio::test]
    async fn stderr_failure_log_omits_stderr_text_and_path() {
        let temp_dir = tempdir().expect("tempdir");
        let secret_file = temp_dir.path().join("private_f2_target.jpg");
        std::fs::write(&secret_file, b"dummy").expect("write target");

        let token = "UNIQUE_STDERR_F2_TOKEN_8472";
        let fake_src = format!(
            "use std::io::Write;\nfn main() {{\n    let mut err = std::io::stderr().lock();\n    writeln!(err, \"{token} /Users/alice/private_f2_target.jpg\").unwrap();\n    std::process::exit(3);\n}}\n"
        );
        let fake_exe = compile_native_fake(temp_dir.path(), "fake_fail_stderr_f2", &fake_src);
        let adapter = ExifToolAdapter::with_executable(fake_exe);
        let err = adapter
            .extract_metadata(&secret_file, Some(Duration::from_secs(5)))
            .await
            .expect_err("non-zero exit with empty stdout must fail");
        assert!(matches!(
            err,
            MetadataError::ExecutionFailed { code: Some(3) }
        ));
        assert!(!err.to_string().contains(token));

        let log_line = ExifToolAdapter::format_exec_failure_log(Some(3), token.len() + 34);
        assert!(log_line.contains("status=Some(3)"), "{log_line}");
        assert!(log_line.contains("stderr_bytes="), "{log_line}");
        assert!(!log_line.contains(token), "{log_line}");
        assert!(!log_line.contains("private_f2_target.jpg"), "{log_line}");
    }

    #[tokio::test]
    async fn concurrency_limit_is_two() {
        let temp_dir = tempdir().expect("tempdir");
        let state_dir = temp_dir.path().join("state");
        std::fs::create_dir_all(&state_dir).expect("create state dir");

        // Escape backslashes for Windows path string literal inside generated Rust source.
        let state_dir_escaped = state_dir.to_string_lossy().replace('\\', "\\\\");
        let fake_src = format!(
            r##"
use std::io::Read;
use std::path::Path;
use std::time::Duration;

fn acquire_lock(lock_dir: &Path) {{
    while std::fs::create_dir(lock_dir).is_err() {{
        std::thread::sleep(Duration::from_millis(2));
    }}
}}

fn main() {{
    let mut stdin_buf = String::new();
    std::io::stdin().read_to_string(&mut stdin_buf).expect("read stdin");
    let input_path = stdin_buf.lines().next().expect("stdin path").trim();
    let stem = Path::new(input_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("stem")
        .to_string();

    let state_dir = Path::new("{state_dir_escaped}");
    let lock_dir = state_dir.join("lock");
    let cur_file = state_dir.join("cur.txt");
    let max_file = state_dir.join("max.txt");
    let active_marker = state_dir.join(format!("active_{{stem}}"));
    let release_marker = state_dir.join(format!("release_{{stem}}"));

    acquire_lock(&lock_dir);
    let cur: usize = std::fs::read_to_string(&cur_file)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
        + 1;
    let prev_max: usize = std::fs::read_to_string(&max_file)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    std::fs::write(&cur_file, cur.to_string()).expect("write cur");
    std::fs::write(&max_file, cur.max(prev_max).to_string()).expect("write max");
    std::fs::write(&active_marker, "1").expect("write active");
    let _ = std::fs::remove_dir(&lock_dir);

    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !release_marker.exists() && std::time::Instant::now() < deadline {{
        std::thread::sleep(Duration::from_millis(10));
    }}

    acquire_lock(&lock_dir);
    let cur: usize = std::fs::read_to_string(&cur_file)
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .saturating_sub(1);
    std::fs::write(&cur_file, cur.to_string()).expect("write cur dec");
    let _ = std::fs::remove_file(&active_marker);
    let _ = std::fs::remove_dir(&lock_dir);

    println!("{{}}", r#"[{{"ImageWidth": 320, "ImageHeight": 240}}]"#);
}}
"##
        );

        let fake_exe = compile_native_fake(temp_dir.path(), "fake_concurrency", &fake_src);
        let inputs: Vec<PathBuf> = (0..3)
            .map(|i| {
                let p = temp_dir.path().join(format!("task_{i}.jpg"));
                std::fs::write(&p, b"dummy").expect("write input");
                p
            })
            .collect();

        let handles: Vec<_> = inputs
            .iter()
            .map(|input| {
                let exe = fake_exe.clone();
                let path = input.clone();
                tokio::spawn(async move {
                    let adapter = ExifToolAdapter::with_executable(exe);
                    adapter
                        .extract_metadata(&path, Some(Duration::from_secs(15)))
                        .await
                })
            })
            .collect();

        // Poll until 2 tasks are actively running inside the fake executable.
        let poll_deadline = Instant::now() + Duration::from_secs(10);
        let active_indices = loop {
            let active: Vec<usize> = (0..3)
                .filter(|i| state_dir.join(format!("active_task_{i}")).exists())
                .collect();
            if active.len() == 2 {
                break active;
            }
            assert!(
                Instant::now() < poll_deadline,
                "timed out waiting for 2 active tasks; saw {active:?}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        };

        let waiting_idx = (0..3)
            .find(|i| !active_indices.contains(i))
            .expect("one task must still be waiting");
        assert!(
            !state_dir
                .join(format!("active_task_{waiting_idx}"))
                .exists(),
            "third task must wait while 2 permits are held"
        );

        // Release one of the two running tasks and prove the third starts only afterwards.
        let first_to_release = active_indices[0];
        let second_running = active_indices[1];
        std::fs::write(
            state_dir.join(format!("release_task_{first_to_release}")),
            "go",
        )
        .expect("release first task");

        let wait_third_deadline = Instant::now() + Duration::from_secs(10);
        while !state_dir
            .join(format!("active_task_{waiting_idx}"))
            .exists()
        {
            assert!(
                Instant::now() < wait_third_deadline,
                "third task never started after first task released its permit"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // Release remaining tasks and collect all results.
        std::fs::write(
            state_dir.join(format!("release_task_{second_running}")),
            "go",
        )
        .expect("release second task");
        std::fs::write(state_dir.join(format!("release_task_{waiting_idx}")), "go")
            .expect("release third task");

        for h in handles {
            let meta = h
                .await
                .expect("task join")
                .expect("extract_metadata must succeed");
            assert_eq!(meta.width, Some(320));
            assert_eq!(meta.height, Some(240));
        }

        let max_overlap: usize = std::fs::read_to_string(state_dir.join("max.txt"))
            .expect("read max.txt")
            .trim()
            .parse()
            .expect("parse max");
        assert!(
            max_overlap <= 2,
            "max concurrent ExifTool processes must be <= 2, got {max_overlap}"
        );
        assert_eq!(max_overlap, 2, "expected 2 overlapping processes");
    }

    #[tokio::test]
    async fn test_exiftool_success() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available for testing");
        let fixtures = fixtures_dir();
        let file = fixtures.join("image_orientation_6.jpg");

        let meta = adapter
            .extract_metadata(&file, None)
            .await
            .expect("Metadata extraction must succeed");

        assert_eq!(meta.width, Some(640));
        assert_eq!(meta.height, Some(480));
        assert_eq!(meta.orientation, Some(6));
        assert_eq!(meta.camera_make.as_deref(), Some("PhotoCorp"));
        assert_eq!(meta.camera_model.as_deref(), Some("CameraPro 1"));
        assert_eq!(meta.date_taken.as_deref(), Some("2026:06:15 14:30:00"));
        assert_eq!(meta.date_taken_status, ExtractionStatus::Success);
    }

    #[tokio::test]
    async fn test_exiftool_rejects_non_absolute_path() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let rel_path = Path::new("tests/fixtures/generated/image_orientation_6.jpg");

        let err = adapter
            .extract_metadata(rel_path, None)
            .await
            .expect_err("Non-absolute path must be rejected");

        match err {
            MetadataError::NonAbsolutePath => (),
            other => panic!("Expected NonAbsolutePath, got: {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_exiftool_missing_file() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let temp_dir = tempdir().expect("tempdir");
        let missing = temp_dir.path().join("does_not_exist.jpg");

        let err = adapter
            .extract_metadata(&missing, None)
            .await
            .expect_err("Missing file must fail");

        match err {
            MetadataError::FileNotFound => (),
            other => panic!("Expected FileNotFound, got: {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_exiftool_malformed_output() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let fixtures = fixtures_dir();
        let txt_file = fixtures.join("not_an_image.txt");

        // Plain text file has no image width/height or EXIF tags, or returns an ExifTool error tag
        let result = adapter.extract_metadata(&txt_file, None).await;
        // Either ExifTool returns an error tag or returns empty/partial metadata without panicking
        match result {
            Ok(meta) => {
                // Should not have camera make/model
                assert_eq!(meta.camera_make, None);
                assert_eq!(meta.date_taken_status, ExtractionStatus::Failed);
            }
            Err(MetadataError::ParseError) => {}
            Err(e) => panic!("Expected Ok(empty) or ParseError, got: {:?}", e),
        }

        // Test explicit invalid JSON parse fails cleanly without leaking payload
        let invalid_json = "X".repeat(300).into_bytes();
        let parse_err = adapter
            .parse_json_output(&invalid_json)
            .expect_err("Must fail on invalid JSON");
        assert!(matches!(parse_err, MetadataError::ParseError));
        assert!(!parse_err.to_string().contains("XXX"));
    }

    #[tokio::test]
    async fn test_exiftool_timeout() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let fixtures = fixtures_dir();
        let file = fixtures.join("image_orientation_6.jpg");

        // Set an impossible 1 nanosecond timeout
        let tiny_timeout = Duration::from_nanos(1);
        let err = adapter
            .extract_metadata(&file, Some(tiny_timeout))
            .await
            .expect_err("Should time out on 1ns timeout");

        match err {
            MetadataError::Timeout(_) => (),
            other => panic!("Expected Timeout error, got: {:?}", other),
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_child_killed_after_timeout() {
        use std::os::unix::fs::PermissionsExt;

        let temp_dir = tempdir().expect("tempdir");
        let script_path = temp_dir.path().join("fake_slow_exiftool.sh");
        let pid_file = temp_dir.path().join("child.pid");

        // Tiny script spawned directly (not through sh -c in product code).
        // It writes its own PID to a file, then executes sleep.
        let script_content = format!(
            "#!/bin/sh\necho $$ > \"{}\"\nexec /bin/sleep 30\n",
            pid_file.display()
        );
        std::fs::write(&script_path, script_content).expect("Failed to write script");
        let mut perms = std::fs::metadata(&script_path)
            .expect("metadata")
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).expect("set_permissions");

        let adapter = ExifToolAdapter::with_executable(script_path);
        let dummy_input = temp_dir.path().join("dummy.jpg");
        std::fs::write(&dummy_input, b"dummy content").expect("write dummy");

        let timeout = Duration::from_millis(1000);
        let err = adapter
            .extract_metadata(&dummy_input, Some(timeout))
            .await
            .expect_err("Expected timeout error");

        match err {
            MetadataError::Timeout(_) => (),
            other => panic!("Expected Timeout, got: {:?}", other),
        }

        // Read the PID written by the child script
        assert!(pid_file.exists(), "Child PID file must exist");
        let pid_str = std::fs::read_to_string(&pid_file).expect("read pid file");
        let pid: i32 = pid_str.trim().parse().expect("valid pid integer");

        // Declare kill from libc / libSystem to assert the child process no longer exists
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }

        // Wait briefly for OS cleanup
        tokio::time::sleep(Duration::from_millis(50)).await;

        let res = unsafe { kill(pid, 0) };
        assert_eq!(
            res, -1,
            "Child process {} must no longer exist after timeout and kill",
            pid
        );
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        // ESRCH (3) = No such process
        assert_eq!(errno, 3, "errno must be ESRCH (3), got: {}", errno);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn test_child_killed_after_timeout_windows() {
        let temp_dir = tempdir().expect("tempdir");
        let pid_file = temp_dir.path().join("win_child.pid");
        let pid_file_escaped = pid_file.to_string_lossy().replace('\\', "\\\\");

        // Native single-process Windows executable (never goes through cmd.exe, no grandchildren).
        let fake_src = format!(
            r#"
use std::time::Duration;
fn main() {{
    std::fs::write("{pid_file_escaped}", std::process::id().to_string()).expect("write pid");
    std::thread::sleep(Duration::from_secs(30));
}}
"#
        );
        let fake_exe = compile_native_fake(temp_dir.path(), "fake_slow_win_exiftool", &fake_src);

        let recorded_pid = Arc::new(Mutex::new(None));
        let adapter = ExifToolAdapter::with_pid_recorder(fake_exe, Arc::clone(&recorded_pid));
        let dummy_input = temp_dir.path().join("dummy.jpg");
        std::fs::write(&dummy_input, b"dummy content").expect("write dummy");

        let err = adapter
            .extract_metadata(&dummy_input, Some(Duration::from_millis(1000)))
            .await
            .expect_err("Expected timeout error on Windows");
        assert!(
            matches!(err, MetadataError::Timeout(_)),
            "Expected Timeout, got: {err:?}"
        );

        let hook_pid = recorded_pid
            .lock()
            .expect("pid lock")
            .expect("hook must capture spawned child PID");
        assert!(pid_file.exists(), "Child PID file must exist");
        let pid_str = std::fs::read_to_string(&pid_file).expect("read pid file");
        let file_pid: u32 = pid_str.trim().parse().expect("valid pid integer");
        assert_eq!(hook_pid, file_pid, "Hook PID and child PID file must match");

        // Prove through Windows OS (`tasklist`) that the process is gone.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let output = std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {file_pid}"), "/FO", "CSV", "/NH"])
                .output()
                .expect("run tasklist");
            assert!(output.status.success(), "tasklist failed");
            let stdout = String::from_utf8_lossy(&output.stdout);
            let pid_token = format!("\"{file_pid}\"");
            if !stdout.contains(&pid_token) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Windows child process {file_pid} is still alive in tasklist output: {stdout}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[tokio::test]
    async fn test_exiftool_non_ascii_filename() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let fixtures = fixtures_dir();
        let src_file = fixtures.join("image_orientation_6.jpg");
        assert!(src_file.exists());

        let temp_dir = tempdir().expect("tempdir");
        // Non-ASCII filename containing Cyrillic, Japanese, and accented characters
        let non_ascii_name = "фото_写真_café_2026.jpg";
        let target_file = temp_dir.path().join(non_ascii_name);
        std::fs::copy(&src_file, &target_file).expect("copy fixture to non-ascii path");

        let meta = adapter
            .extract_metadata(&target_file, None)
            .await
            .expect("Metadata extraction for non-ASCII path should succeed");

        assert_eq!(meta.orientation, Some(6));
        assert_eq!(meta.width, Some(640));
        assert_eq!(meta.height, Some(480));
    }

    #[tokio::test]
    async fn test_exiftool_long_path() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let fixtures = fixtures_dir();
        let src_file = fixtures.join("image_orientation_6.jpg");
        assert!(src_file.exists());

        let temp_dir = tempdir().expect("tempdir");
        // Build a deeply nested directory path exceeding 260 characters
        let mut deep_dir = temp_dir.path().to_path_buf();
        for i in 0..10 {
            deep_dir = deep_dir.join(format!("long_path_segment_{:02}_abcdefghij", i));
        }
        std::fs::create_dir_all(&deep_dir).expect("create deep dirs");
        let long_file = deep_dir.join("image_deeply_nested_orientation_6.jpg");
        std::fs::copy(&src_file, &long_file).expect("copy to long path");

        // Verify total path length is indeed > 260 characters
        let path_len = long_file.to_string_lossy().len();
        assert!(
            path_len > 260,
            "Target path must exceed 260 characters, was: {}",
            path_len
        );

        let meta = adapter
            .extract_metadata(&long_file, None)
            .await
            .expect("Metadata extraction for long path (>260 chars) should succeed");

        assert_eq!(meta.orientation, Some(6));
    }

    #[test]
    fn raw_preview_args_never_request_thumbnail_image_and_use_stdin_path() {
        for flag in ["-JpgFromRaw", "-PreviewImage", "-OtherImage"] {
            let args = raw_preview_args_for_os(false, flag);
            assert!(args.contains(&"-b"));
            assert!(args.contains(&"-m"));
            assert!(args.contains(&flag));
            assert!(!args.contains(&"-ThumbnailImage"));
            assert_eq!(&args[args.len() - 2..], &["-@", "-"]);
        }
        let win_args = raw_preview_args_for_os(true, "-JpgFromRaw");
        assert!(win_args.contains(&"WindowsLongPath=1"));
    }

    #[test]
    fn looks_like_jpeg_checks_header_and_min_size() {
        let mut valid = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
        valid.resize(MIN_RAW_PREVIEW_BYTES, 0);
        assert!(looks_like_jpeg(&valid));

        let mut too_small = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
        too_small.resize(MIN_RAW_PREVIEW_BYTES - 1, 0);
        assert!(!looks_like_jpeg(&too_small));

        let mut bad_magic = vec![0x89u8, b'P', b'N', b'G'];
        bad_magic.resize(MIN_RAW_PREVIEW_BYTES, 0);
        assert!(!looks_like_jpeg(&bad_magic));
    }

    #[tokio::test]
    async fn raw_preview_no_preview_on_non_image_dng() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let temp = tempdir().expect("tempdir");
        let bad_dng = temp.path().join("x.dng");
        std::fs::copy(fixtures_dir().join("not_an_image.txt"), &bad_dng).expect("copy");
        let err = adapter
            .extract_raw_preview(&bad_dng, Duration::from_secs(10))
            .await
            .expect_err("non-image .dng must fail with NoPreview");
        assert_eq!(err, RawPreviewError::NoPreview);
    }

    #[tokio::test]
    async fn raw_prefers_largest_listed_tag_over_thumbnail() {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex};

        let make_jpeg_payload = |marker: u8| {
            let mut bytes = vec![0xFFu8, 0xD8, 0xFF, 0xE0, marker];
            bytes.resize(MIN_RAW_PREVIEW_BYTES, marker);
            bytes
        };

        let run_case = |tags: HashMap<&'static str, Vec<u8>>| async move {
            let order = Arc::new(Mutex::new(Vec::<String>::new()));
            let tags_ref = &tags;
            let order_ref = Arc::clone(&order);
            let res = extract_raw_preview_with(|tag_flag| {
                let key = tag_flag.trim_start_matches('-').to_string();
                let bytes = tags_ref.get(key.as_str()).cloned().unwrap_or_default();
                let order_inner = Arc::clone(&order_ref);
                async move {
                    order_inner
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(tag_flag);
                    Ok(bytes)
                }
            })
            .await;
            let queried = order
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            (res, queried)
        };

        // 1. When all tags including ThumbnailImage exist, JpgFromRaw wins first.
        let mut all_tags = HashMap::new();
        all_tags.insert("ThumbnailImage", make_jpeg_payload(0x11));
        all_tags.insert("OtherImage", make_jpeg_payload(0x22));
        all_tags.insert("PreviewImage", make_jpeg_payload(0x33));
        all_tags.insert("JpgFromRaw", make_jpeg_payload(0x44));
        let (res, queried) = run_case(all_tags).await;
        let extracted = res.expect("JpgFromRaw must be selected");
        assert_eq!(extracted.tag, "JpgFromRaw");
        assert_eq!(extracted.bytes[4], 0x44);
        assert_eq!(queried, vec!["-JpgFromRaw"]);

        // 2. Without JpgFromRaw, PreviewImage is tried before OtherImage and ThumbnailImage.
        let mut without_jpg = HashMap::new();
        without_jpg.insert("ThumbnailImage", make_jpeg_payload(0x11));
        without_jpg.insert("OtherImage", make_jpeg_payload(0x22));
        without_jpg.insert("PreviewImage", make_jpeg_payload(0x33));
        let (res, queried) = run_case(without_jpg).await;
        let extracted = res.expect("PreviewImage must be selected");
        assert_eq!(extracted.tag, "PreviewImage");
        assert_eq!(extracted.bytes[4], 0x33);
        assert_eq!(queried, vec!["-JpgFromRaw", "-PreviewImage"]);

        // 3. With only OtherImage and ThumbnailImage, OtherImage wins and ThumbnailImage is never queried.
        let mut only_other = HashMap::new();
        only_other.insert("ThumbnailImage", make_jpeg_payload(0x11));
        only_other.insert("OtherImage", make_jpeg_payload(0x22));
        let (res, queried) = run_case(only_other).await;
        let extracted = res.expect("OtherImage must be selected");
        assert_eq!(extracted.tag, "OtherImage");
        assert_eq!(extracted.bytes[4], 0x22);
        assert_eq!(queried, vec!["-JpgFromRaw", "-PreviewImage", "-OtherImage"]);

        // 4. With only ThumbnailImage present, NoPreview is returned and ThumbnailImage is never used.
        let mut only_thumb = HashMap::new();
        only_thumb.insert("ThumbnailImage", make_jpeg_payload(0x11));
        let (res, queried) = run_case(only_thumb).await;
        assert_eq!(res, Err(RawPreviewError::NoPreview));
        assert_eq!(queried, vec!["-JpgFromRaw", "-PreviewImage", "-OtherImage"]);
    }

    #[test]
    fn batch_timeout_and_output_cap_are_bounded() {
        assert!(batch_timeout(0) >= DEFAULT_TIMEOUT);
        assert!(batch_timeout(1) >= DEFAULT_TIMEOUT);
        assert!(batch_timeout(50) > batch_timeout(10));
        assert_eq!(batch_output_cap(0), MAX_OUTPUT_BYTES);
        assert_eq!(batch_output_cap(1), MAX_OUTPUT_BYTES);
        assert_eq!(batch_output_cap(1000), MAX_BATCH_OUTPUT_BYTES);
    }

    struct FakeBatchExtractor {
        calls: std::sync::atomic::AtomicUsize,
        handler:
            Box<dyn Fn(&[PathBuf]) -> Result<Vec<Map<String, Value>>, BatchError> + Send + Sync>,
    }

    impl FakeBatchExtractor {
        fn new<F>(handler: F) -> Self
        where
            F: Fn(&[PathBuf]) -> Result<Vec<Map<String, Value>>, BatchError>
                + Send
                + Sync
                + 'static,
        {
            Self {
                calls: std::sync::atomic::AtomicUsize::new(0),
                handler: Box::new(handler),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl BatchExtractor for FakeBatchExtractor {
        fn extract_batch<'a>(
            &'a self,
            paths: &'a [PathBuf],
            _timeout: Duration,
            _max_output_bytes: usize,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>>
        {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let res = (self.handler)(paths);
            Box::pin(async move { res })
        }
    }

    #[tokio::test]
    async fn batch_matches_results_by_position() {
        let paths: Vec<PathBuf> = (0..3)
            .map(|i| PathBuf::from(format!("/fake/photo_{i}.jpg")))
            .collect();
        let extractor = FakeBatchExtractor::new(|batch| {
            // Deliberately emit misleading SourceFile names to prove position matching ignores SourceFile.
            Ok(batch
                .iter()
                .enumerate()
                .map(|(idx, p)| {
                    let mut m = Map::new();
                    m.insert(
                        "SourceFile".into(),
                        Value::String(format!("/wrong/order_{}.jpg", 99 - idx)),
                    );
                    m.insert(
                        "IFD0:Model".into(),
                        Value::String(
                            p.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                        ),
                    );
                    m
                })
                .collect())
        });

        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("bisection ok");
        assert_eq!(out.len(), 3);
        for (i, item) in out.into_iter().enumerate() {
            let map = item.expect("item ok");
            assert_eq!(
                map.get("IFD0:Model").and_then(Value::as_str),
                Some(format!("photo_{i}.jpg").as_str())
            );
        }
    }

    #[tokio::test]
    async fn item_count_mismatch_splits_the_batch() {
        let paths: Vec<PathBuf> = (0..4)
            .map(|i| PathBuf::from(format!("/fake/f_{i}.jpg")))
            .collect();
        let extractor = FakeBatchExtractor::new(|batch| {
            if batch.len() > 1 {
                // Return wrong number of items for any multi-file batch.
                return Ok(vec![Map::new()]);
            }
            let mut m = Map::new();
            m.insert(
                "IFD0:Make".into(),
                Value::String(batch[0].to_string_lossy().into_owned()),
            );
            Ok(vec![m])
        });

        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("split succeeds");
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(Result::is_ok));
        assert_eq!(extractor.call_count(), 7);
    }

    #[tokio::test]
    async fn poison_file_in_batch_of_50_is_isolated_and_49_succeed() {
        let paths: Vec<PathBuf> = (0..50)
            .map(|i| PathBuf::from(format!("/fake/img_{i:02}.jpg")))
            .collect();
        let poison = PathBuf::from("/fake/img_37.jpg");
        let poison_for_fn = poison.clone();

        let extractor = FakeBatchExtractor::new(move |batch| {
            if batch.contains(&poison_for_fn) {
                return Err(BatchError::Crashed);
            }
            Ok(batch
                .iter()
                .map(|p| {
                    let mut m = Map::new();
                    m.insert(
                        "IFD0:Model".into(),
                        Value::String(
                            p.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                        ),
                    );
                    m
                })
                .collect())
        });

        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("bisection finishes");
        assert_eq!(out.len(), 50);
        for (i, item) in out.iter().enumerate() {
            if i == 37 {
                assert_eq!(*item, Err("exiftool_crashed"));
            } else {
                assert!(item.is_ok(), "file {i} must succeed");
            }
        }
        assert!(
            extractor.call_count() <= 13,
            "1 poison file in 50 must take at most 13 runs, took {}",
            extractor.call_count()
        );
    }

    #[tokio::test]
    async fn two_poison_files_are_isolated() {
        let paths: Vec<PathBuf> = (0..20)
            .map(|i| PathBuf::from(format!("/fake/img_{i:02}.jpg")))
            .collect();
        let p1 = PathBuf::from("/fake/img_03.jpg");
        let p2 = PathBuf::from("/fake/img_16.jpg");

        let extractor = FakeBatchExtractor::new(move |batch| {
            if batch.contains(&p1) || batch.contains(&p2) {
                return Err(BatchError::InvalidOutput);
            }
            Ok(batch.iter().map(|_| Map::new()).collect())
        });

        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("bisection finishes");
        assert_eq!(out.len(), 20);
        for (i, item) in out.iter().enumerate() {
            if i == 3 || i == 16 {
                assert_eq!(*item, Err("invalid_output"));
            } else {
                assert!(item.is_ok(), "file {i} must succeed");
            }
        }
    }

    #[tokio::test]
    async fn timeout_in_batch_splits_it() {
        let paths: Vec<PathBuf> = (0..6)
            .map(|i| PathBuf::from(format!("/fake/t_{i}.jpg")))
            .collect();
        let slow = PathBuf::from("/fake/t_4.jpg");
        let extractor = FakeBatchExtractor::new(move |batch| {
            if batch.contains(&slow) {
                return Err(BatchError::Timeout);
            }
            Ok(batch.iter().map(|_| Map::new()).collect())
        });

        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("split ok");
        assert_eq!(out[4], Err("timeout"));
        assert_eq!(out.iter().filter(|r| r.is_ok()).count(), 5);
    }

    #[tokio::test]
    async fn single_failing_file_is_marked_failed_with_a_code() {
        let paths = vec![PathBuf::from("/fake/only_bad.jpg")];
        let extractor = FakeBatchExtractor::new(|_| Err(BatchError::OutputTooLarge));
        let out = extract_batch_with_bisection(&extractor, &paths)
            .await
            .expect("single failure returns item error");
        assert_eq!(out, vec![Err("output_too_large")]);
    }

    #[tokio::test]
    async fn real_exiftool_batch_of_three_files_keeps_order() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let fixtures = fixtures_dir();
        let paths = vec![
            fixtures.join("image_orientation_1.jpg"),
            fixtures.join("image_orientation_6.jpg"),
            fixtures.join("image_plain.png"),
        ];

        let items = adapter
            .extract_metadata_batch(&paths, None, None)
            .await
            .expect("batch of 3 must succeed");
        assert_eq!(items.len(), 3);

        // Positional order check: 1st is orientation 1 JPEG, 2nd is orientation 6 JPEG, 3rd is PNG.
        assert_eq!(
            items[0].get("File:FileType").and_then(Value::as_str),
            Some("JPEG")
        );
        assert_eq!(
            items[0].get("IFD0:Orientation").and_then(Value::as_i64),
            Some(1)
        );
        assert_eq!(
            items[1].get("File:FileType").and_then(Value::as_str),
            Some("JPEG")
        );
        assert_eq!(
            items[1].get("IFD0:Orientation").and_then(Value::as_i64),
            Some(6)
        );
        assert_eq!(
            items[2].get("File:FileType").and_then(Value::as_str),
            Some("PNG")
        );
    }

    #[tokio::test]
    async fn real_exiftool_unknown_file_type_constant_matches() {
        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
        let temp = tempdir().expect("tempdir");
        let bin_path = temp.path().join("unknown_blob.bin");
        std::fs::write(
            &bin_path,
            [0x13u8, 0x37, 0x99, 0xAA, 0xBB, 0xCC, 0x00, 0xFF],
        )
        .expect("write binary blob");

        let items = adapter
            .extract_metadata_batch(&[bin_path], None, None)
            .await
            .expect("exiftool returns JSON item");
        assert_eq!(items.len(), 1);
        let err_val = items[0]
            .get("ExifTool:Error")
            .and_then(Value::as_str)
            .expect("ExifTool:Error must be present");
        assert_eq!(err_val, EXIFTOOL_UNKNOWN_FILE_TYPE);
        let norm = normalize_exiftool_item(&items[0], "unknown_blob.bin", 1_000, false, 2026);
        assert_eq!(
            norm.extraction_status,
            MetadataExtractionStatus::Unsupported
        );
        assert_eq!(norm.error_code, None);
    }
}
