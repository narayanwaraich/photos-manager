use super::{
    check_pixel_limit, DerivativeGenError, ImageProcessor, ImageProcessorError,
    ThumbnailGenOptions, ThumbnailResult,
};
use libvips::ops::{self, ForeignKeep, Interesting, Size, ThumbnailOptions, WebpsaveOptions};
use libvips::{bindings, VipsApp, VipsImage};
use std::ffi::CString;
use std::path::Path;
use std::sync::OnceLock;

static INIT_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());
static VIPS_APP: OnceLock<VipsApp> = OnceLock::new();
static VIPS_OP_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Locks a mutex guarding `()`. If another thread panicked while holding the
/// lock, the mutex is poisoned, but since it guards `()`, no corrupted data
/// exists, so we recover with `into_inner`.
fn lock_mutex(mutex: &std::sync::Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads and clears the libvips process-wide error buffer, returning a copy of
/// the current error text (or `fallback` if empty or null).
///
/// # Concurrency & V1 model (verify before use, checked 2026-12-07)
///
/// Per the libvips documentation ("Threading",
/// <https://www.libvips.org/API/current/using-threads.html>):
/// - *"Generally, libvips is threaded and thread-safe, with a few exceptions"*
///   (only mutable drawing operations and `VipsRegion` are restricted; `VipsImage`
///   values are immutable once constructed).
/// - Errors are written to *"a single global error buffer shared by all threads"*,
///   so text read from the buffer on one thread may come from another thread's failure.
///
/// Under **V1** (`VipsImageProcessor::new()` / `with_mutex_mode(true)`),
/// `generate_derivative_atomic` runs `VipsImage::new_from_file`,
/// `ops::thumbnail_with_opts`, and `ops::webpsave_with_opts` concurrently across up to
/// `GENERATION_CONCURRENCY_LIMIT` worker threads without holding `VIPS_OP_MUTEX`.
/// `VIPS_OP_MUTEX` is acquired only inside `clear_vips_error` after an operation fails
/// to call `read_vips_error` and rewind the shared buffer (`vips_error_buffer_copy()`
/// also locks `vips__global_lock` internally and frees via `bindings::g_free`).
///
/// **D28 guarantee:** `generate_derivative_atomic` (`src-tauri/src/image_pipeline/vips.rs`)
/// discards the error text returned by `read_vips_error` and returns only typed
/// `DerivativeGenError` variants (`OriginalUnreadable`, `DecodeFailed`, `TooManyPixels`,
/// `IoFailed`). Those variants are mapped without any error text in
/// `execute_generation_job` (`src-tauri/src/image_pipeline/derivatives.rs:1098-1109`),
/// so no decision, log line, or response ever uses the shared global error text.
/// (Legacy `generate_thumbnail` and `write_rgb_jpeg` still hold `VIPS_OP_MUTEX` across
/// the full call.)
fn read_vips_error(fallback: &str) -> String {
    // SAFETY: `vips_error_buffer_copy()` atomically copies and rewinds (clears)
    // the process-wide libvips error buffer under `vips__global_lock`.
    // If the error buffer is empty or uninitialized, g_strdup(NULL) returns NULL.
    // If non-null, the pointer is a valid C string owned by us, which we read
    // into a Rust String and then free immediately using GLib's `g_free`.
    // We do not call `vips_error_clear()` separately because `vips_error_buffer_copy()`
    // already clears the buffer under the lock.
    unsafe {
        let err_ptr = bindings::vips_error_buffer_copy();
        if !err_ptr.is_null() {
            let s = std::ffi::CStr::from_ptr(err_ptr)
                .to_string_lossy()
                .to_string();
            bindings::g_free(err_ptr as *mut std::ffi::c_void);
            if s.is_empty() {
                fallback.to_string()
            } else {
                s
            }
        } else {
            fallback.to_string()
        }
    }
}

/// Initialise libvips once, at app start, before any worker thread.
///
/// Returns `Ok(())` on success or `Err(ImageProcessorError)` if
/// libvips cannot be initialised. This function is idempotent: calling
/// it after a successful init is a no-op.
///
/// # Preconditions
///
/// `VIPS_BLOCK_UNTRUSTED` must already be set in the environment
/// before calling this (done as the first statement of `main()`).
pub fn init() -> Result<(), ImageProcessorError> {
    // If already initialised, return Ok immediately.
    if VIPS_APP.get().is_some() {
        return Ok(());
    }

    let _guard = lock_mutex(&INIT_MUTEX);
    if VIPS_APP.get().is_some() {
        return Ok(());
    }

    let app = VipsApp::new("photos-manager", false).map_err(|e| {
        ImageProcessorError::Processing(format!("Failed to initialize libvips: {}", e))
    })?;

    // Block untrusted loaders at the API level.
    // SAFETY: These are simple C FFI calls that set integer flags in
    // libvips's global state. They are safe to call once at startup
    // before any image operations.
    unsafe {
        bindings::vips_block_untrusted_set(1);
        for name in [
            c"svgload".as_ptr(),
            c"svgload_buffer".as_ptr(),
            c"VipsForeignLoadSvg".as_ptr(),
            c"VipsForeignLoadSvgFile".as_ptr(),
            c"VipsForeignLoadSvgBuffer".as_ptr(),
            c"magickload".as_ptr(),
            c"magickload_buffer".as_ptr(),
            c"VipsForeignLoadMagick".as_ptr(),
            c"VipsForeignLoadMagickFile".as_ptr(),
            c"VipsForeignLoadMagickBuffer".as_ptr(),
        ] {
            bindings::vips_operation_block_set(name, 1);
        }
    }

    // Store the initialised app. If another thread raced us (should
    // not happen at startup), the duplicate init is harmless because
    // VipsApp::new is idempotent in libvips.
    let _ = VIPS_APP.set(app);
    Ok(())
}

pub struct VipsImageProcessor {
    _app: &'static VipsApp,
    narrow_error_mutex: bool,
    #[cfg(test)]
    fail_after_temp_write: std::sync::atomic::AtomicBool,
}

impl VipsImageProcessor {
    /// Creates a new `VipsImageProcessor` using V1 narrow error-clear mutex.
    ///
    /// Ensures libvips is initialised and stores a reference to the `VipsApp` instance.
    pub fn new() -> Result<Self, ImageProcessorError> {
        Self::with_mutex_mode(true)
    }

    /// Creates a `VipsImageProcessor` with explicit mutex mode (`false` = V0 full-op, `true` = V1 error-clear-only).
    pub fn with_mutex_mode(narrow_error_mutex: bool) -> Result<Self, ImageProcessorError> {
        init()?;
        let app = VIPS_APP.get().ok_or_else(|| {
            ImageProcessorError::Processing(
                "libvips initialization succeeded but VIPS_APP is unset".into(),
            )
        })?;
        Ok(Self {
            _app: app,
            narrow_error_mutex,
            #[cfg(test)]
            fail_after_temp_write: std::sync::atomic::AtomicBool::new(false),
        })
    }

    #[cfg(test)]
    pub fn set_fail_after_temp_write(&self, fail: bool) {
        self.fail_after_temp_write
            .store(fail, std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(test)]
    pub fn write_rgb_jpeg(
        &self,
        rgb: &[u8],
        width: u32,
        height: u32,
        output_path: &Path,
        quality: i32,
    ) -> Result<(), ImageProcessorError> {
        let output_str = output_path.to_str().ok_or_else(|| {
            ImageProcessorError::Processing("Invalid non-UTF8 output path for libvips".into())
        })?;
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).map_err(ImageProcessorError::Io)?;
        }
        let _op_lock = lock_mutex(&VIPS_OP_MUTEX);
        let img =
            VipsImage::new_from_memory(rgb, width as i32, height as i32, 3, ops::BandFormat::Uchar)
                .map_err(|e| {
                    let detail = read_vips_error(&format!("{:?}", e));
                    ImageProcessorError::Processing(format!("Image from memory failed: {detail}"))
                })?;
        let jpeg_opts = ops::JpegsaveOptions {
            q: quality,
            ..Default::default()
        };
        ops::jpegsave_with_opts(&img, output_str, &jpeg_opts).map_err(|e| {
            let detail = read_vips_error(&format!("{:?}", e));
            ImageProcessorError::Processing(format!("JPEG save failed: {detail}"))
        })?;
        Ok(())
    }
}

impl ImageProcessor for VipsImageProcessor {
    fn generate_thumbnail(
        &self,
        input_path: &Path,
        output_path: &Path,
        max_edge: u32,
    ) -> Result<ThumbnailResult, ImageProcessorError> {
        if !input_path.exists() {
            return Err(ImageProcessorError::FileNotFound(
                input_path.to_string_lossy().to_string(),
            ));
        }

        let input_str = input_path.to_str().ok_or_else(|| {
            ImageProcessorError::Processing("Invalid non-UTF8 input path for libvips".into())
        })?;

        let output_str = output_path.to_str().ok_or_else(|| {
            ImageProcessorError::Processing("Invalid non-UTF8 output path for libvips".into())
        })?;

        // Thumbnail options: max bounding box (max_edge x max_edge), auto-rotate upright (no_rotate: false),
        // no cropping (crop: None)
        let opts = ThumbnailOptions {
            height: max_edge as i32,
            size: Size::Both,
            no_rotate: false,
            crop: Interesting::None,
            export_profile: "srgb".into(),
            ..Default::default()
        };

        // Serialise libvips thumbnailing and error buffer reading to prevent concurrent
        // operations from clearing or clobbering each other's error text (STATUS risk 37, spec §3.3).
        let _op_lock = lock_mutex(&VIPS_OP_MUTEX);

        let thumb = ops::thumbnail_with_opts(input_str, max_edge as i32, &opts).map_err(|e| {
            let detail = read_vips_error(&format!("{:?}", e));
            ImageProcessorError::Processing(format!("Thumbnail failed: {}", detail))
        })?;

        let width = thumb.get_width() as u32;
        let height = thumb.get_height() as u32;

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).map_err(ImageProcessorError::Io)?;
        }

        let webp_opts = WebpsaveOptions {
            q: 80,
            keep: ForeignKeep::None,
            ..Default::default()
        };

        ops::webpsave_with_opts(&thumb, output_str, &webp_opts).map_err(|e| {
            let detail = read_vips_error(&format!("{:?}", e));
            ImageProcessorError::Processing(format!("WebP save failed: {}", detail))
        })?;

        Ok(ThumbnailResult { width, height })
    }

    fn generate_derivative_atomic(
        &self,
        input_path: &Path,
        output_path: &Path,
        options: ThumbnailGenOptions,
    ) -> Result<ThumbnailResult, DerivativeGenError> {
        // Distinguish unreadable/missing/permission-denied originals before invoking libvips,
        // so offline or temporarily inaccessible files never mark an asset as `error`.
        if std::fs::File::open(input_path).is_err() {
            return Err(DerivativeGenError::OriginalUnreadable);
        }

        let input_str = input_path
            .to_str()
            .ok_or(DerivativeGenError::OriginalUnreadable)?;

        let parent = output_path.parent().ok_or(DerivativeGenError::IoFailed)?;
        std::fs::create_dir_all(parent).map_err(|_| DerivativeGenError::IoFailed)?;

        let stem = output_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("derivative");
        let temp_path = parent.join(format!(".tmp-{}-{}.webp", uuid::Uuid::now_v7(), stem));
        let temp_str = temp_path.to_str().ok_or(DerivativeGenError::IoFailed)?;

        // Verify the cache directory is writable before invoking libvips so a cache-dir I/O
        // failure is classified as IoFailed rather than a decode failure on the original.
        let _probe_file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|_| DerivativeGenError::IoFailed)?;
        drop(_probe_file);

        // Guard ensuring a temporary file is always removed on any early return or failure.
        struct TempCleanup<'a>(&'a Path);
        impl Drop for TempCleanup<'_> {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(self.0);
            }
        }
        let cleanup = TempCleanup(&temp_path);

        let opts = ThumbnailOptions {
            height: options.max_edge as i32,
            size: Size::Down,
            no_rotate: false,
            crop: Interesting::None,
            export_profile: "srgb".into(),
            ..Default::default()
        };

        let clear_vips_error = |fallback: &str| {
            let _err_lock = lock_mutex(&VIPS_OP_MUTEX);
            let _ = read_vips_error(fallback);
        };

        let run_vips_pipeline = || -> Result<(u32, u32), DerivativeGenError> {
            // Header-only open via vips_image_new_from_file (lazy demand-driven in libvips)
            // enforces the 200 MP limit before full pixel decoding.
            let header_img = match VipsImage::new_from_file(input_str) {
                Ok(img) => img,
                Err(_) => {
                    clear_vips_error("header_read_failed");
                    if std::fs::File::open(input_path).is_err() {
                        return Err(DerivativeGenError::OriginalUnreadable);
                    }
                    return Err(DerivativeGenError::DecodeFailed);
                }
            };
            let raw_w = header_img.get_width();
            let raw_h = header_img.get_height();
            drop(header_img);

            if raw_w <= 0 || raw_h <= 0 {
                return Err(DerivativeGenError::DecodeFailed);
            }
            check_pixel_limit(raw_w as u32, raw_h as u32)?;

            let thumb = match ops::thumbnail_with_opts(input_str, options.max_edge as i32, &opts) {
                Ok(img) => img,
                Err(_) => {
                    clear_vips_error("thumbnail_failed");
                    if std::fs::File::open(input_path).is_err() {
                        return Err(DerivativeGenError::OriginalUnreadable);
                    }
                    return Err(DerivativeGenError::DecodeFailed);
                }
            };

            let w = thumb.get_width();
            let h = thumb.get_height();
            if w <= 0 || h <= 0 {
                return Err(DerivativeGenError::DecodeFailed);
            }

            let webp_opts = WebpsaveOptions {
                q: options.quality,
                keep: ForeignKeep::None,
                ..Default::default()
            };

            if ops::webpsave_with_opts(&thumb, temp_str, &webp_opts).is_err() {
                clear_vips_error("webpsave_failed");
                if std::fs::File::open(input_path).is_err() {
                    return Err(DerivativeGenError::OriginalUnreadable);
                }
                return Err(DerivativeGenError::DecodeFailed);
            }

            Ok((w as u32, h as u32))
        };

        let (width, height) = if self.narrow_error_mutex {
            // V1: concurrent libvips decode/save; mutex only around clearing the global error buffer.
            run_vips_pipeline()?
        } else {
            // V0: serialise the full libvips header, thumbnail, WebP save, and error buffer clear.
            let _op_lock = lock_mutex(&VIPS_OP_MUTEX);
            run_vips_pipeline()?
        };

        // Fsync temporary file before atomic rename (spec §7.1).
        // Open with write access because Windows FlushFileBuffers (called by sync_all)
        // rejects read-only handles with ERROR_ACCESS_DENIED.
        let temp_file = std::fs::OpenOptions::new()
            .write(true)
            .open(&temp_path)
            .map_err(|_| DerivativeGenError::IoFailed)?;
        temp_file
            .sync_all()
            .map_err(|_| DerivativeGenError::IoFailed)?;
        drop(temp_file);

        #[cfg(test)]
        if self
            .fail_after_temp_write
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(DerivativeGenError::IoFailed);
        }

        std::fs::rename(&temp_path, output_path).map_err(|_| DerivativeGenError::IoFailed)?;
        // Rename succeeded; disarm temporary-file removal guard.
        std::mem::forget(cleanup);

        Ok(ThumbnailResult { width, height })
    }

    fn is_loader_supported(&self, loader: &str) -> bool {
        // Disallowed untrusted loaders are blocked at startup and never supported in product code
        if loader == "svgload" || loader == "magickload" {
            return false;
        }
        let Ok(c_op) = CString::new("VipsOperation") else {
            return false;
        };
        let Ok(c_loader) = CString::new(loader) else {
            return false;
        };
        unsafe { bindings::vips_type_find(c_op.as_ptr(), c_loader.as_ptr()) != 0 }
    }

    fn query_supported_loaders(&self) -> Vec<String> {
        let candidates = [
            "jpegload", "pngload", "webpload", "tiffload", "heifload", "gifload",
        ];
        candidates
            .into_iter()
            .filter(|&c| self.is_loader_supported(c))
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    fn fixtures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("tests")
            .join("fixtures")
            .join("generated")
    }

    #[test]
    fn test_vips_thumbnail_rotated_jpeg() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let input_file = fixtures.join("image_orientation_6.jpg");
        assert!(input_file.exists(), "Fixture {:?} must exist", input_file);

        let temp_dir = tempdir().expect("Failed to create tempdir");
        let output_file = temp_dir.path().join("thumb_rot6.webp");

        // 640x480 with orientation 6 has upright geometry 480x640.
        // Bounded within max edge 320, dimensions must be 240x320.
        let result = processor
            .generate_thumbnail(&input_file, &output_file, 320)
            .expect("Thumbnail generation failed");

        assert_eq!(result.width, 240);
        assert_eq!(result.height, 320);
        assert!(output_file.exists());
        assert!(std::fs::metadata(&output_file).unwrap().len() > 0);
    }

    #[test]
    fn test_vips_thumbnail_png() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let input_file = fixtures.join("image_plain.png");
        assert!(input_file.exists(), "Fixture {:?} must exist", input_file);

        let temp_dir = tempdir().expect("Failed to create tempdir");
        let output_file = temp_dir.path().join("thumb_plain.webp");

        // 640x480 PNG bounded within max edge 320 must be 320x240.
        let result = processor
            .generate_thumbnail(&input_file, &output_file, 320)
            .expect("Thumbnail generation failed");

        assert_eq!(result.width, 320);
        assert_eq!(result.height, 240);
        assert!(output_file.exists());
    }

    #[test]
    fn test_vips_missing_file_error() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let temp_dir = tempdir().expect("Failed to create tempdir");
        let nonexistent = temp_dir.path().join("nonexistent.jpg");
        let output_file = temp_dir.path().join("out.webp");

        let err = processor
            .generate_thumbnail(&nonexistent, &output_file, 320)
            .expect_err("Must fail for missing file");

        match err {
            ImageProcessorError::FileNotFound(_) => (),
            other => panic!("Expected FileNotFound error, got: {:?}", other),
        }
    }

    #[test]
    fn test_vips_blocks_svgload() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");

        let fixtures = fixtures_dir();
        let svg_file = fixtures.join("fixture_blocked.svg");
        assert!(
            svg_file.exists(),
            "SVG fixture fixture_blocked.svg must exist"
        );

        let temp_dir = tempdir().expect("tempdir");
        let out_file = temp_dir.path().join("out_svg.webp");
        let result = processor.generate_thumbnail(&svg_file, &out_file, 100);
        assert!(
            result.is_err(),
            "Loading SVG must fail because untrusted loaders are blocked"
        );
        let err_msg = result.unwrap_err().to_string();
        println!("Expected SVG failure message: {}", err_msg);
        assert!(
            err_msg.contains("not a known file format") || err_msg.contains("blocked"),
            "Error message must indicate untrusted loader failure / unknown file format, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_vips_supported_loaders_reports_real_codecs() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let loaders = processor.query_supported_loaders();
        println!("Supported libvips loaders on this system: {:?}", loaders);

        // Standard loaders must be present
        assert!(loaders.contains(&"jpegload".to_string()));
        assert!(loaders.contains(&"pngload".to_string()));
        assert!(loaders.contains(&"webpload".to_string()));
    }

    /// Two failing operations in a row each return their own message
    /// (no stale text from the first leaks into the second).
    #[test]
    fn test_vips_error_buffer_no_stale_text() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let temp_dir = tempdir().expect("tempdir");

        // First failure: a corrupt file
        let corrupt1 = temp_dir.path().join("corrupt1.jpg");
        std::fs::write(&corrupt1, b"not a jpeg").expect("write corrupt1");
        let out1 = temp_dir.path().join("out1.webp");
        let err1 = processor
            .generate_thumbnail(&corrupt1, &out1, 100)
            .expect_err("corrupt1 must fail");
        let msg1 = err1.to_string();

        // Second failure: a different corrupt file
        let corrupt2 = temp_dir.path().join("corrupt2.png");
        std::fs::write(&corrupt2, b"also not a png").expect("write corrupt2");
        let out2 = temp_dir.path().join("out2.webp");
        let err2 = processor
            .generate_thumbnail(&corrupt2, &out2, 100)
            .expect_err("corrupt2 must fail");
        let msg2 = err2.to_string();

        println!("Error 1: {}", msg1);
        println!("Error 2: {}", msg2);

        // Both must have non-empty error text naming their respective files
        assert!(!msg1.is_empty(), "Error 1 must not be empty");
        assert!(!msg2.is_empty(), "Error 2 must not be empty");
        assert!(
            msg1.contains("corrupt1.jpg"),
            "Error 1 must name corrupt1.jpg, got: {}",
            msg1
        );
        assert!(
            msg2.contains("corrupt2.png"),
            "Error 2 must name corrupt2.png, got: {}",
            msg2
        );

        // The errors are from different calls and must not carry stale text.
        // `read_vips_error` clears the buffer on read, so msg2 must not contain msg1's file name.
        assert!(
            !msg2.contains("corrupt1.jpg"),
            "Error 2 must not carry stale text from Error 1, got: {}",
            msg2
        );
    }

    #[test]
    fn test_vips_blocks_magickload() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        assert!(!processor.is_loader_supported("magickload"));

        let type_id = unsafe {
            let Ok(c_op) = CString::new("VipsOperation") else {
                return;
            };
            let Ok(c_loader) = CString::new("magickload") else {
                return;
            };
            bindings::vips_type_find(c_op.as_ptr(), c_loader.as_ptr())
        };

        if type_id == 0 {
            // Clean custom build without ImageMagick (D18)
            println!("magickload type not registered in libvips (type_id = 0)");
        } else {
            // Dev Homebrew build with ImageMagick: operation is blocked at API level via
            // vips_block_untrusted_set(1) + vips_operation_block_set("magickload", 1).
            println!(
                "magickload type registered ({}), verifying blocked status",
                type_id
            );
            let _op_lock = lock_mutex(&VIPS_OP_MUTEX);
            let fixtures = fixtures_dir();
            let input_file = fixtures.join("image_plain.png");
            let c_filename = CString::new(input_file.to_string_lossy().as_ref())
                .expect("valid CString filename");
            let mut out_img: *mut bindings::VipsImage = std::ptr::null_mut();
            let rc = unsafe {
                bindings::vips_call(
                    c"magickload".as_ptr(),
                    c_filename.as_ptr(),
                    &mut out_img as *mut *mut bindings::VipsImage,
                    std::ptr::null::<std::ffi::c_void>(),
                )
            };
            let err_text = read_vips_error("(empty)");
            println!("magickload call rc={}, error: {}", rc, err_text.trim());
            assert_ne!(rc, 0, "Blocked magickload call must fail");
            assert!(
                out_img.is_null(),
                "Blocked magickload call must not return an image"
            );
            assert!(
                err_text.contains("operation is blocked") || err_text.contains("blocked"),
                "Expected magickload to fail because it is blocked, got: {}",
                err_text
            );
        }
    }

    #[test]
    fn derivative_write_is_atomic_and_leaves_old_file_on_failure() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let input_file = fixtures.join("image_plain.png");
        let temp_dir = tempdir().expect("tempdir");
        let out_file = temp_dir.path().join("asset.webp");

        let sentinel = b"existing-valid-webp-bytes";
        std::fs::write(&out_file, sentinel).expect("write sentinel");

        processor.set_fail_after_temp_write(true);
        let err = processor
            .generate_derivative_atomic(
                &input_file,
                &out_file,
                ThumbnailGenOptions {
                    max_edge: 256,
                    quality: 80,
                },
            )
            .expect_err("hook must fail after temp write");
        assert_eq!(err, DerivativeGenError::IoFailed);

        // Previous file must be untouched and no temp file left behind
        let after = std::fs::read(&out_file).expect("read sentinel");
        assert_eq!(after, sentinel);
        let entries: Vec<_> = std::fs::read_dir(temp_dir.path())
            .expect("read_dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(entries.len(), 1, "only the final file should remain");
    }

    #[test]
    fn parallel_failing_and_succeeding_decodes_report_their_own_outcome() {
        let processor = std::sync::Arc::new(VipsImageProcessor::with_mutex_mode(true).expect("V1"));
        let fixtures = fixtures_dir();
        let temp_dir = tempdir().expect("tempdir");

        let valid_rot6 = fixtures.join("image_orientation_6.jpg");
        let valid_plain = fixtures.join("image_plain.png");
        let corrupt = fixtures.join("corrupt_truncated.jpg");
        let missing = temp_dir.path().join("does_not_exist.jpg");

        let rounds = 16usize;
        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for r in 0..rounds {
                for kind in 0..4usize {
                    let proc = std::sync::Arc::clone(&processor);
                    let out = temp_dir.path().join(format!("out_{r}_{kind}.webp"));
                    let src = match kind {
                        0 => valid_rot6.clone(),
                        1 => corrupt.clone(),
                        2 => valid_plain.clone(),
                        _ => missing.clone(),
                    };
                    handles.push((
                        kind,
                        s.spawn(move || {
                            proc.generate_derivative_atomic(
                                &src,
                                &out,
                                ThumbnailGenOptions {
                                    max_edge: 256,
                                    quality: 80,
                                },
                            )
                        }),
                    ));
                }
            }

            for (kind, handle) in handles {
                let res = handle.join().expect("thread join");
                match kind {
                    0 => {
                        let ok = res.expect("valid rot6 must succeed");
                        assert_eq!((ok.width, ok.height), (192, 256));
                    }
                    1 => {
                        assert_eq!(
                            res,
                            Err(DerivativeGenError::DecodeFailed),
                            "corrupt file must report DecodeFailed"
                        );
                    }
                    2 => {
                        let ok = res.expect("valid plain png must succeed");
                        assert_eq!((ok.width, ok.height), (256, 192));
                    }
                    _ => {
                        assert_eq!(
                            res,
                            Err(DerivativeGenError::OriginalUnreadable),
                            "missing file must report OriginalUnreadable"
                        );
                    }
                }
            }
        });
    }

    /// Probes whether this libvips build can actually decode the HEIC fixture
    /// (some builds register `heifload` for AVIF without an HEVC decoder).
    fn can_decode_heic_fixture(processor: &VipsImageProcessor, fixture_path: &Path) -> bool {
        if !processor.is_loader_supported("heifload") {
            return false;
        }
        let Ok(probe_dir) = tempdir() else {
            return false;
        };
        let probe_out = probe_dir.path().join("probe_heic.webp");
        processor
            .generate_derivative_atomic(
                fixture_path,
                &probe_out,
                ThumbnailGenOptions {
                    max_edge: 64,
                    quality: 80,
                },
            )
            .is_ok()
    }

    #[test]
    fn thumbnail_of_orientation_6_jpeg_and_heic_is_upright() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let temp_dir = tempdir().expect("tempdir");

        // 640x480 with orientation 6 -> upright 480x640 -> max_edge 320 -> 240x320
        let jpg_out = temp_dir.path().join("jpg_rot6.webp");
        let jpg_res = processor
            .generate_derivative_atomic(
                &fixtures.join("image_orientation_6.jpg"),
                &jpg_out,
                ThumbnailGenOptions {
                    max_edge: 320,
                    quality: 80,
                },
            )
            .expect("jpeg orientation 6");
        assert_eq!((jpg_res.width, jpg_res.height), (240, 320));

        let heic_fixture = fixtures.join("image_orientation_6.heic");
        let require_heic = std::env::var("REQUIRE_HEIC").as_deref() == Ok("1");
        let can_decode_heic = can_decode_heic_fixture(&processor, &heic_fixture);
        if require_heic {
            assert!(
                can_decode_heic,
                "REQUIRE_HEIC=1 but this libvips cannot decode {}",
                heic_fixture.display()
            );
        }
        if can_decode_heic {
            let heic_out = temp_dir.path().join("heic_rot6.webp");
            let heic_res = processor
                .generate_derivative_atomic(
                    &heic_fixture,
                    &heic_out,
                    ThumbnailGenOptions {
                        max_edge: 320,
                        quality: 80,
                    },
                )
                .expect("heic orientation 6");
            assert_eq!((heic_res.width, heic_res.height), (240, 320));
        } else {
            println!("SKIPPED HEIC half: this libvips cannot decode the fixture");
        }
    }

    #[test]
    fn thumbnail_size_never_exceeds_requested_edge() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let temp_dir = tempdir().expect("tempdir");

        for (file, edge) in [
            ("image_orientation_1.jpg", 256u32),
            ("image_orientation_6.jpg", 256u32),
            ("image_plain.png", 256u32),
            ("image_plain.png", 2048u32),
        ] {
            let out = temp_dir.path().join(format!("{file}_{edge}.webp"));
            let res = processor
                .generate_derivative_atomic(
                    &fixtures.join(file),
                    &out,
                    ThumbnailGenOptions {
                        max_edge: edge,
                        quality: 80,
                    },
                )
                .expect("generate");
            assert!(
                res.width <= edge && res.height <= edge,
                "{file} exceeded edge {edge}: {}x{}",
                res.width,
                res.height
            );
        }
    }

    #[test]
    fn images_above_200_megapixels_are_refused_before_decoding() {
        assert_eq!(check_pixel_limit(20_000, 10_000), Ok(()));
        assert_eq!(
            check_pixel_limit(20_001, 10_000),
            Err(DerivativeGenError::TooManyPixels)
        );
        assert_eq!(
            check_pixel_limit(0, 100),
            Err(DerivativeGenError::DecodeFailed)
        );

        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let temp_dir = tempdir().expect("tempdir");
        let huge_jpg = temp_dir.path().join("huge_header.jpg");
        let out_webp = temp_dir.path().join("huge.webp");
        // Minimal 61-byte JPEG SOF0 header claiming 20,000 x 15,000 = 300 MP (> 200 MP),
        // which libvips reads via header inspection without allocating/decoding pixels.
        let minimal_300mp_jpeg: [u8; 61] = [
            0xFF, 0xD8, // SOI
            0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x3A, 0x98, 0x4E, 0x20, 0x01, 0x01, 0x11,
            0x00, // SOF0: 15000h x 20000w
            0xFF, 0xC4, 0x00, 0x1F, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06,
            0x07, 0x08, 0x09, 0x0A, 0x0B, // DHT
            0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, // SOS
            0x00, 0xFF, 0xD9, // EOI
        ];
        std::fs::write(&huge_jpg, minimal_300mp_jpeg).expect("write huge header jpg");

        let err = processor
            .generate_derivative_atomic(
                &huge_jpg,
                &out_webp,
                ThumbnailGenOptions {
                    max_edge: 256,
                    quality: 80,
                },
            )
            .expect_err("300 MP image must be refused");
        assert_eq!(err, DerivativeGenError::TooManyPixels);
        assert!(!out_webp.exists());
    }

    #[test]
    #[ignore = "Benchmark for Task 2A report measurement"]
    fn measure_thumbnail_generation_speed_on_fixtures() {
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new failed");
        let fixtures = fixtures_dir();
        let temp_dir = tempdir().expect("tempdir");

        for (name, file) in [
            ("JPEG", "image_orientation_1.jpg"),
            ("HEIC", "image_orientation_6.heic"),
            ("PNG", "image_plain.png"),
        ] {
            let input = fixtures.join(file);
            if file.ends_with(".heic") && !can_decode_heic_fixture(&processor, &input) {
                println!("{name}: skipped (this libvips cannot decode the fixture)");
                continue;
            }
            // Warmup
            let warm = temp_dir.path().join("warm.webp");
            processor
                .generate_derivative_atomic(
                    &input,
                    &warm,
                    ThumbnailGenOptions {
                        max_edge: 256,
                        quality: 80,
                    },
                )
                .expect("warmup");

            let runs = 30usize;
            for trial in 1..=3 {
                let start = std::time::Instant::now();
                for i in 0..runs {
                    let out = temp_dir.path().join(format!("{name}_{trial}_{i}.webp"));
                    processor
                        .generate_derivative_atomic(
                            &input,
                            &out,
                            ThumbnailGenOptions {
                                max_edge: 256,
                                quality: 80,
                            },
                        )
                        .expect("bench run");
                }
                let elapsed = start.elapsed();
                let fps = runs as f64 / elapsed.as_secs_f64();
                println!(
                    "BENCH {name} trial={trial}: {runs} thumbs in {:.3}s = {:.1} files/s",
                    elapsed.as_secs_f64(),
                    fps
                );
            }
        }
    }
}
