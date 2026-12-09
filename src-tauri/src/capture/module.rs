//! Phase 14.1 — dynamic module ABI host side. Loads a `libsspmod_*.so` that
//! exports `ssp_module_api` (a `#[repr(C)]` vtable, see `ssp-module.h`) and
//! calls `process` per frame. The ABI is a stable C boundary; a bad module
//! fails typed and the host drops the frame (never crashes). Behind `encode`.
//!
//! Routing (14.1 remainder): `pipeline::session` loads the enabled registry
//! at take start and calls [`ModuleHandle::apply`] per frame on the encoder
//! thread — never on the PipeWire producer thread (ARCHITECTURE §6: the
//! producer never blocks). A module that errors is disabled for the rest of
//! the take by the caller; the take itself never fails for a module fault.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use crate::util::error::CoreError;

pub const SSP_MODULE_ABI_VERSION: u32 = 1;

/// `#[repr(C)]` mirror of `SspModuleFrame` (ssp-module.h). Field order and
/// types must match the header exactly.
#[repr(C)]
pub struct ModuleFrame {
    pub drm_fd: i32,
    pub fourcc: u32,
    pub modifier: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pts_us: u64,
    pub data: *const u8,
    pub data_len: usize,
}

/// `#[repr(C)]` mirror of `SspModuleApi` (the exported vtable).
#[repr(C)]
#[derive(Clone, Copy)]
struct ModuleApi {
    abi_version: u32,
    init: Option<unsafe extern "C" fn() -> i32>,
    process: Option<unsafe extern "C" fn(*mut ModuleFrame) -> i32>,
    deinit: Option<unsafe extern "C" fn()>,
    param_count: u32,
    params: *const ModuleParam,
}

/// `#[repr(C)]` mirror of `SspModuleParam` (14.1 dynamic property).
#[repr(C)]
pub(crate) struct ModuleParam {
    name: *const std::os::raw::c_char,
    type_: u32,
    min: f32,
    max: f32,
    def: f32,
}

/// A module parameter mapped to a host control (14.1 properties engine).
/// The schema is public API for the later UI pass; no host control consumes
/// it yet, so dead-code is intentional until that locked-UI task lands.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    pub name: String,
    pub kind: ParamKind,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Float,
    Int,
    Bool,
}

impl ParamSpec {
    /// Map a C descriptor to a host spec (pure; the UI renders from this).
    #[allow(dead_code)]
    pub(crate) fn from_c(p: &ModuleParam) -> Option<Self> {
        // Audit B5: the descriptor comes from untrusted native code —
        // a null name, unknown kind, inverted or non-finite range is a
        // malformed descriptor, never UB in the host.
        if p.name.is_null() {
            return None;
        }
        let name = unsafe { std::ffi::CStr::from_ptr(p.name) }
            .to_string_lossy()
            .into_owned();
        if name.is_empty() {
            return None;
        }
        let kind = match p.type_ {
            0 => ParamKind::Float,
            1 => ParamKind::Int,
            2 => ParamKind::Bool,
            _ => return None,
        };
        if !p.min.is_finite() || !p.max.is_finite() || !p.def.is_finite() || p.min > p.max {
            return None;
        }
        Some(Self {
            name,
            kind,
            min: p.min,
            max: p.max,
            default: p.def.clamp(p.min, p.max),
        })
    }
}

// SAFETY: the vtable and descriptor array point into memory owned by the
// loaded `Library`. The library is kept alive by `ModuleHandle` and all
// calls are serialized by the recording worker's module mutex. Raw pointers
// are part of the stable C ABI and are not dereferenced by another thread.
unsafe impl Send for ModuleApi {}
unsafe impl Send for ModuleHandle {}

/// A loaded module: the library handle + its resolved vtable.
pub struct ModuleHandle {
    /// Source path, for tracing/diagnostics (the §6 cadence law wants one
    /// honest line when a module is skipped or disabled).
    pub path: PathBuf,
    // The library must outlive the vtable; declared first so it drops last.
    _lib: libloading::Library,
    api: ModuleApi,
}

impl ModuleHandle {
    /// dlopen a module and resolve its `ssp_module_api` vtable.
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        // Audit S2 defense in depth: never dlopen a symlink or non-file,
        // even if a caller skipped the directory inspection.
        let meta = std::fs::symlink_metadata(path).map_err(|err| {
            CoreError::capture(
                "module.load_failed",
                false,
                format!("module load failed: {err}"),
            )
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(CoreError::capture(
                "module.load_failed",
                false,
                "module is not a regular file".to_string(),
            ));
        }
        let lib = unsafe { libloading::Library::new(path) }.map_err(|err| {
            CoreError::capture(
                "module.load_failed",
                false,
                format!("module load failed: {err}"),
            )
        })?;
        let sym = unsafe { lib.get::<*const ModuleApi>(b"ssp_module_api\0") }.map_err(|err| {
            CoreError::capture(
                "module.load_failed",
                false,
                format!("module missing ssp_module_api: {err}"),
            )
        })?;
        let ptr: *const ModuleApi = *sym;
        let api = unsafe { *ptr };
        if api.abi_version != SSP_MODULE_ABI_VERSION {
            return Err(CoreError::capture(
                "module.load_failed",
                false,
                format!(
                    "module ABI {} != host {}",
                    api.abi_version, SSP_MODULE_ABI_VERSION
                ),
            ));
        }
        if api.process.is_none() {
            return Err(CoreError::capture(
                "module.load_failed",
                false,
                "module has no process fn".to_string(),
            ));
        }
        if let Some(init) = api.init {
            let rc = unsafe { init() };
            if rc != 0 {
                return Err(CoreError::capture(
                    "module.load_failed",
                    false,
                    format!("module init failed: {rc}"),
                ));
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            _lib: lib,
            api,
        })
    }

    /// The module's dynamic-property descriptors (14.1), for the UI engine.
    /// Audit B5: `param_count` is untrusted — capped at MAX_PARAMS and a
    /// null array yields no specs instead of a wild read.
    #[allow(dead_code)]
    pub fn params(&self) -> Vec<ParamSpec> {
        const MAX_PARAMS: usize = 256;
        if self.api.params.is_null() {
            return Vec::new();
        }
        let declared = self.api.param_count as usize;
        if declared > MAX_PARAMS {
            tracing::warn!(
                path = %self.path.display(),
                declared,
                "module param_count exceeds cap; truncating"
            );
        }
        let n = declared.min(MAX_PARAMS);
        (0..n)
            .filter_map(|i| ParamSpec::from_c(unsafe { &*self.api.params.add(i) }))
            .collect()
    }

    /// Process one frame in place (the module may transform it). Typed error
    /// on failure; the caller drops the frame.
    pub fn process(&self, frame: &mut ModuleFrame) -> Result<(), CoreError> {
        let f = self.api.process.ok_or_else(|| {
            CoreError::capture(
                "module.process_failed",
                false,
                "module has no process fn".to_string(),
            )
        })?;
        let rc = unsafe { f(frame as *mut ModuleFrame) };
        if rc == 0 {
            Ok(())
        } else {
            Err(CoreError::capture(
                "module.process_failed",
                false,
                format!("module process failed: {rc}"),
            ))
        }
    }

    /// 14.1 routing: map a pipeline `Frame` onto the C ABI and run `process`
    /// in place. System-memory frames hand the module a writable host
    /// pointer; DMA-BUF frames hand the fd + geometry (zero-copy — the
    /// module maps/mutates the device buffer itself, PLAN 10.1/10.2 seam).
    /// Dimensions are never changed by the host mapping: a module that
    /// needs a different geometry is out of ABI scope (the header's
    /// in-place contract); the host re-derives `data_len` from the frame.
    pub fn apply(&self, frame: &mut crate::pipeline::Frame) -> Result<(), CoreError> {
        let mut mf = match &frame.dmabuf {
            Some(d) => ModuleFrame {
                drm_fd: {
                    use std::os::fd::AsRawFd;
                    d.fd.as_raw_fd()
                },
                fourcc: d.fourcc,
                modifier: d.modifier,
                width: d.width,
                height: d.height,
                stride: d.stride,
                pts_us: frame.pts_us,
                data: std::ptr::null(),
                data_len: 0,
            },
            None => ModuleFrame {
                drm_fd: -1,
                fourcc: 0,
                modifier: 0,
                width: frame.width,
                height: frame.height,
                stride: frame.stride,
                pts_us: frame.pts_us,
                // SAFETY of the handoff: the frame is exclusively owned by
                // the consumer thread for this call; the ABI contract is
                // in-place mutation within `data_len` (ssp-module.h).
                data: frame.data.as_mut_ptr(),
                data_len: frame.data.len(),
            },
        };
        self.process(&mut mf)
    }
}

impl Drop for ModuleHandle {
    fn drop(&mut self) {
        if let Some(deinit) = self.api.deinit {
            unsafe { deinit() };
        }
    }
}

/// SHA-256 (hex) of a file's bytes, streamed. `None` when unreadable.
pub(crate) fn sha256_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

/// Audit S2 trust inspection for one module directory. Returns the
/// regular `.so` files eligible for hashing/loading, or a human reason
/// the whole directory is refused. Rules: real directory (no symlink),
/// owned by the current uid, not group/world-writable; each `.so` a
/// regular file (symlinks skipped) canonically inside the directory.
pub fn inspect_module_dir(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let meta =
        std::fs::symlink_metadata(dir).map_err(|_| "module directory unavailable".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("module directory is not a real directory".into());
    }
    let owner = crate::starship_bridge::current_uid();
    if owner.is_some() && meta.uid() != owner.unwrap() {
        return Err("module directory is not owned by the current user".into());
    }
    if meta.mode() & 0o022 != 0 {
        return Err("module directory is group/world-writable".into());
    }
    let canon_dir =
        std::fs::canonicalize(dir).map_err(|_| "module directory unavailable".to_string())?;
    let entries = std::fs::read_dir(dir).map_err(|_| "module directory unavailable".to_string())?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("so") {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if m.file_type().is_symlink() || !m.is_file() {
            tracing::warn!(path = %path.display(), "module file skipped: not a regular file");
            continue;
        }
        match std::fs::canonicalize(&path) {
            Ok(canon) if canon.parent() == Some(canon_dir.as_path()) => files.push(path),
            _ => {
                tracing::warn!(path = %path.display(), "module file skipped: escapes its directory")
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Audit S2: filename → SHA-256 map for a trusted directory (recorded as
/// pins when the user enables the entry). Hashing only — never dlopens.
pub fn fingerprint_dir(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let files = inspect_module_dir(dir)?;
    let mut out = BTreeMap::new();
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        match sha256_file(&path) {
            Some(hash) => {
                out.insert(name, hash);
            }
            None => return Err("module file unreadable".into()),
        }
    }
    Ok(out)
}

/// Load every trusted, pin-matching `*.so` in a module directory (the
/// `[modules]` registry `dir`). Fail-closed (audit S2): untrusted
/// directories, unpinned files, and hash mismatches are refused with a
/// logged reason; one bad module never blocks the rest.
pub fn load_dir(dir: &Path, pins: &BTreeMap<String, String>) -> Vec<ModuleHandle> {
    let mut out = Vec::new();
    let files = match inspect_module_dir(dir) {
        Ok(files) => files,
        Err(reason) => {
            tracing::warn!(dir = %dir.display(), reason, "module directory refused");
            return out;
        }
    };
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        let Some(expected) = pins.get(&name) else {
            tracing::warn!(path = %path.display(), "module skipped: no recorded trust pin");
            continue;
        };
        match sha256_file(&path) {
            Some(actual) if &actual == expected => {}
            Some(_) => {
                tracing::warn!(path = %path.display(), "module skipped: SHA-256 changed since trust was recorded");
                continue;
            }
            None => {
                tracing::warn!(path = %path.display(), "module skipped: unreadable for hashing");
                continue;
            }
        }
        match ModuleHandle::load(&path) {
            Ok(m) => out.push(m),
            Err(err) => tracing::warn!(path = %path.display(), error = %err, "module load skipped"),
        }
    }
    out
}

/// Load every enabled registry directory (settings `[modules]`).
pub fn load_enabled(entries: &[crate::settings::ModuleEntry]) -> Vec<ModuleHandle> {
    let mut out = Vec::new();
    for entry in entries.iter().filter(|e| e.enabled) {
        out.extend(load_dir(Path::new(&entry.dir), &entry.pins));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_library_is_an_error() {
        let r = ModuleHandle::load(Path::new("/nonexistent/libsspmod_x.so"));
        assert!(r.is_err(), "missing lib must error");
    }

    #[test]
    fn empty_dir_loads_nothing() {
        let dir = tempfile::tempdir().expect("tmp");
        assert!(load_dir(dir.path(), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn disabled_entries_are_skipped() {
        let entries = vec![crate::settings::ModuleEntry {
            dir: "/nonexistent".into(),
            enabled: false,
            params: Default::default(),
            pins: Default::default(),
        }];
        assert!(load_enabled(&entries).is_empty());
    }

    #[test]
    fn param_from_c_maps_kind_and_range() {
        let name = std::ffi::CString::new("threshold").expect("cstr");
        let p = ModuleParam {
            name: name.as_ptr(),
            type_: 1,
            min: 0.0,
            max: 1.0,
            def: 0.5,
        };
        let spec = ParamSpec::from_c(&p).expect("valid descriptor maps");
        assert_eq!(spec.name, "threshold");
        assert_eq!(spec.kind, ParamKind::Int);
        assert_eq!(spec.default, 0.5);
    }

    /// 14.1 cdylib gate: compile a sample plugin against the C ABI with a
    /// bare `rustc --crate-type cdylib` (no new dependency), load it through
    /// the real loader, and prove `apply` mutates the host frame in place —
    /// the "third-party filter loads and processes" exit gate at fixture
    /// level. The plugin inverts every byte and fails on even calls when
    /// `SSP_TEST_FAIL_EVEN` is set in its vtable params — kept simple: it
    /// carries one float param and inverts; the failure path is covered by
    /// `apply_failure_is_typed` below with a second fixture.
    fn build_fixture(dir: &Path, file_stem: &str, src: &str) -> PathBuf {
        let src_path = dir.join(format!("{file_stem}.rs"));
        let out = dir.join(format!("libsspmod_{file_stem}.so"));
        std::fs::write(&src_path, src).expect("write fixture source");
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
        let status = std::process::Command::new(rustc)
            .args(["--crate-type", "cdylib", "--edition", "2021", "-O", "-o"])
            .arg(&out)
            .arg(&src_path)
            .status()
            .expect("rustc runs");
        assert!(status.success(), "fixture cdylib compiled");
        out
    }

    const INVERT_SRC: &str = r#"
#[repr(transparent)]
pub struct SyncPtr<T>(*const T);
unsafe impl<T> Sync for SyncPtr<T> {}
impl<T> SyncPtr<T> {
    const fn new(p: *const T) -> Self {
        Self(p)
    }
}
#[repr(C)]
pub struct Frame {
    pub drm_fd: i32,
    pub fourcc: u32,
    pub modifier: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pts_us: u64,
    pub data: *const u8,
    pub data_len: usize,
}
#[repr(C)]
pub struct Param {
    pub name: SyncPtr<std::os::raw::c_char>,
    pub type_: u32,
    pub min: f32,
    pub max: f32,
    pub def: f32,
}
#[repr(C)]
pub struct Api {
    pub abi_version: u32,
    pub init: Option<unsafe extern "C" fn() -> i32>,
    pub process: Option<unsafe extern "C" fn(*mut Frame) -> i32>,
    pub deinit: Option<unsafe extern "C" fn()>,
    pub param_count: u32,
    pub params: SyncPtr<Param>,
}
static GAIN: Param = Param {
    name: SyncPtr::new(b"gain\0".as_ptr() as *const std::os::raw::c_char),
    type_: 0,
    min: 0.0,
    max: 2.0,
    def: 1.0,
};
unsafe extern "C" fn invert(f: *mut Frame) -> i32 {
    if f.is_null() || (*f).data.is_null() {
        return 1;
    }
    let ptr = (*f).data as *mut u8;
    for i in 0..(*f).data_len {
        *ptr.add(i) = !*ptr.add(i);
    }
    0
}
#[no_mangle]
pub static ssp_module_api: Api = Api {
    abi_version: 1,
    init: None,
    process: Some(invert),
    deinit: None,
    param_count: 1,
    params: SyncPtr::new(&GAIN),
};
"#;

    const FAIL_SRC: &str = r#"
#[repr(transparent)]
pub struct SyncPtr<T>(*const T);
unsafe impl<T> Sync for SyncPtr<T> {}
impl<T> SyncPtr<T> {
    const fn new(p: *const T) -> Self {
        Self(p)
    }
}
#[repr(C)]
pub struct Frame {
    pub drm_fd: i32,
    pub fourcc: u32,
    pub modifier: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pts_us: u64,
    pub data: *const u8,
    pub data_len: usize,
}
#[repr(C)]
pub struct Api {
    pub abi_version: u32,
    pub init: Option<unsafe extern "C" fn() -> i32>,
    pub process: Option<unsafe extern "C" fn(*mut Frame) -> i32>,
    pub deinit: Option<unsafe extern "C" fn()>,
    pub param_count: u32,
    pub params: SyncPtr<u8>,
}
unsafe extern "C" fn fail(_f: *mut Frame) -> i32 {
    7
}
#[no_mangle]
pub static ssp_module_api: Api = Api {
    abi_version: 1,
    init: None,
    process: Some(fail),
    deinit: None,
    param_count: 0,
    params: SyncPtr::new(std::ptr::null()),
};
"#;

    fn test_frame(fill: u8) -> crate::pipeline::Frame {
        crate::pipeline::Frame {
            width: 4,
            height: 2,
            stride: 16,
            layout: crate::pipeline::FrameLayout::Bgrx,
            pts_us: 42,
            data: vec![fill; 32],
            dmabuf: None,
        }
    }

    #[test]
    fn cdylib_fixture_loads_and_apply_mutates_in_place() {
        let dir = tempfile::tempdir().expect("tmp");
        let so = build_fixture(dir.path(), "invert", INVERT_SRC);
        let handle = ModuleHandle::load(&so).expect("fixture loads");
        assert_eq!(handle.path, so);
        let params = handle.params();
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "gain");
        assert_eq!(params[0].kind, ParamKind::Float);

        let mut frame = test_frame(0x0F);
        handle.apply(&mut frame).expect("apply succeeds");
        assert!(
            frame.data.iter().all(|&b| b == 0xF0),
            "every byte inverted in place"
        );
        assert_eq!(frame.pts_us, 42, "host frame metadata untouched");
    }

    #[test]
    fn apply_failure_is_typed() {
        let dir = tempfile::tempdir().expect("tmp");
        let so = build_fixture(dir.path(), "failer", FAIL_SRC);
        let handle = ModuleHandle::load(&so).expect("fixture loads");
        let mut frame = test_frame(0x0F);
        let err = handle.apply(&mut frame).expect_err("process rc != 0");
        assert_eq!(err.code(), "module.process_failed");
        assert!(
            frame.data.iter().all(|&b| b == 0x0F),
            "frame untouched on failure"
        );
    }

    #[test]
    fn load_dir_finds_fixture_and_skips_garbage() {
        let dir = tempfile::tempdir().expect("tmp");
        build_fixture(dir.path(), "invert", INVERT_SRC);
        std::fs::write(dir.path().join("libsspmod_garbage.so"), b"not a library")
            .expect("write garbage");
        std::fs::write(dir.path().join("README.txt"), b"ignored").expect("write txt");
        let pins = fingerprint_dir(dir.path()).expect("fixture dir fingerprints");
        let loaded = load_dir(dir.path(), &pins);
        assert_eq!(loaded.len(), 1, "valid module loads, garbage skipped");
        assert!(loaded[0].path.ends_with("libsspmod_invert.so"));
    }

    #[test]
    fn param_from_c_rejects_null_name_and_inverted_range() {
        let null_name = ModuleParam {
            name: std::ptr::null(),
            type_: 0,
            min: 0.0,
            max: 1.0,
            def: 0.5,
        };
        assert!(ParamSpec::from_c(&null_name).is_none());
        let cname = std::ffi::CString::new("x").expect("cstr");
        let inverted = ModuleParam {
            name: cname.as_ptr(),
            type_: 0,
            min: 2.0,
            max: 1.0,
            def: 1.5,
        };
        assert!(ParamSpec::from_c(&inverted).is_none());
        let bad_kind = ModuleParam {
            type_: 99,
            ..inverted
        };
        assert!(ParamSpec::from_c(&bad_kind).is_none());
    }

    #[test]
    fn world_writable_and_symlinked_dirs_are_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("libx.so"), b"bytes").expect("write");
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o777))
            .expect("chmod");
        assert!(fingerprint_dir(dir.path()).is_err());
        assert!(load_dir(dir.path(), &BTreeMap::new()).is_empty());
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
            .expect("restore");
        // Symlinked .so is skipped even in a trusted directory.
        let target = dir.path().join("target.bin");
        std::fs::write(&target, b"bytes").expect("write target");
        std::os::unix::fs::symlink(&target, dir.path().join("liblink.so")).expect("symlink");
        let files = inspect_module_dir(dir.path()).expect("dir inspects");
        assert!(
            files.iter().all(|f| f.file_name().unwrap() != "liblink.so"),
            "symlinked module must be excluded: {files:?}"
        );
        assert!(
            !fingerprint_dir(dir.path())
                .expect("fingerprint")
                .contains_key("liblink.so")
        );
    }

    #[test]
    fn hash_mismatch_refuses_the_module() {
        let dir = tempfile::tempdir().expect("tmp");
        build_fixture(dir.path(), "invert", INVERT_SRC);
        let mut wrong = fingerprint_dir(dir.path()).expect("fingerprint");
        for v in wrong.values_mut() {
            *v = "0".repeat(64);
        }
        assert!(
            load_dir(dir.path(), &wrong).is_empty(),
            "changed hash must refuse"
        );
        let right = fingerprint_dir(dir.path()).expect("fingerprint");
        assert_eq!(load_dir(dir.path(), &right).len(), 1);
    }
}
