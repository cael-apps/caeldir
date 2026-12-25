use crate::treemap::{compute_squarified_treemap, TreemapInput, TreemapRect};
use cael_core::util::{
    canonical_local_path, contains_bidi_control, has_ntfs_ads_colon, is_symlink_or_reparse_path,
    is_unc_or_device_path_str, strip_bidi_controls, strip_verbatim, symlink_targets_unc,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const MAX_SCAN_DEPTH: usize = 256;
pub const MAX_SCAN_NODES: usize = 2_000_000;
pub const DEFAULT_LISTING_LIMIT: usize = 1000;
pub const MAX_LISTING_LIMIT: usize = 5000;
pub const MAX_EXPANDED_IDS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Dir,
    SkippedLink,
}

#[derive(Debug, Clone)]
pub struct DirNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub name_raw: String,
    pub name_display: String,
    pub has_bidi: bool,
    pub kind: EntryKind,
    pub own_size: u64,
    pub total_size: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub ext: String,
    pub children: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtensionStat {
    pub ext: String,
    pub label: String,
    pub total_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ScanStats {
    pub scanned_files: u64,
    pub scanned_dirs: u64,
    pub total_bytes: u64,
    pub skipped_links: u64,
    pub skipped_errors: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanError {
    InvalidRoot(String),
    NotADirectory(String),
    SymlinkRoot(String),
    Io(String),
    Cancelled,
}

impl ScanError {
    pub fn headline(&self) -> &'static str {
        match self {
            Self::InvalidRoot(_) => "Blocked Folder Path",
            Self::NotADirectory(_) => "Not a Folder",
            Self::SymlinkRoot(_) => "Symbolic Link or Junction Blocked",
            Self::Io(_) => "Could Not Scan Folder",
            Self::Cancelled => "Scan Cancelled",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::InvalidRoot(m) | Self::NotADirectory(m) | Self::SymlinkRoot(m) | Self::Io(m) => {
                strip_bidi_controls(m)
            }
            Self::Cancelled => "The scan was cancelled.".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DirTree {
    pub root_path: PathBuf,
    pub root_display: String,
    pub nodes: Vec<DirNode>,
    pub extensions: Vec<ExtensionStat>,
    pub stats: ScanStats,
}

#[derive(Debug, Clone, Serialize)]
pub struct BreadcrumbItem {
    pub id: u32,
    pub name: String,
    pub has_bidi: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortColumn {
    Name,
    #[default]
    Size,
    Percent,
    Files,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DirQuery {
    pub dir_id: u32,
    #[serde(default)]
    pub sort_col: SortColumn,
    #[serde(default)]
    pub sort_dir: SortDirection,
    #[serde(default)]
    pub filter_text: String,
    #[serde(default)]
    pub filter_ext: Option<String>,
    #[serde(default)]
    pub min_size: Option<u64>,
    #[serde(default)]
    pub show_hidden: bool,
    #[serde(default)]
    pub treemap_max_tiles: usize,
    #[serde(default)]
    pub expanded_ids: Vec<u32>,
    #[serde(default)]
    pub offset: usize,
    #[serde(default)]
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirRow {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub name: String,
    pub has_bidi: bool,
    pub kind: EntryKind,
    pub size: u64,
    pub percent: f64,
    pub file_count: u64,
    pub dir_count: u64,
    pub ext: String,
    pub type_label: String,
    pub depth: u16,
    pub is_expanded: bool,
    pub has_children: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DirListing {
    pub dir_id: u32,
    pub parent_id: Option<u32>,
    pub dir_path_display: String,
    pub dir_size: u64,
    pub dir_file_count: u64,
    pub dir_dir_count: u64,
    pub breadcrumbs: Vec<BreadcrumbItem>,
    pub rows: Vec<DirRow>,
    pub total_children: usize,
    pub filtered_children: usize,
    pub offset: usize,
    pub truncated: bool,
    pub treemap: Vec<TreemapRect>,
}

/// Converts a verified local drive path on Windows to a verbatim extended-length path
/// (`\\?\C:\...`) when needed so paths longer than `MAX_PATH` (260 chars) scan cleanly.
#[cfg(target_os = "windows")]
fn to_os_scan_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") {
        return path.to_path_buf();
    }
    let normalized = raw.replace('/', "\\");
    let b = normalized.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
        if normalized.len() >= 240 {
            return PathBuf::from(format!(r"\\?\{normalized}"));
        }
        return PathBuf::from(normalized);
    }
    path.to_path_buf()
}

#[cfg(not(target_os = "windows"))]
fn to_os_scan_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Checks whether `target` is lexically identical to or beneath `root` on a component basis
/// (case-insensitive on Windows, exact on Unix), preventing `C:\foo` matching `C:\foobar`.
pub fn path_is_within_root(root: &Path, target: &Path) -> bool {
    let clean_root = strip_verbatim(root);
    let clean_target = strip_verbatim(target);
    let mut r_comps = clean_root.components();
    let mut t_comps = clean_target.components();
    loop {
        match (r_comps.next(), t_comps.next()) {
            (None, _) => return true,
            (Some(_), None) => return false,
            (Some(rc), Some(tc)) => {
                if !components_equal(&rc, &tc) {
                    return false;
                }
            }
        }
    }
}

fn components_equal(a: &Component<'_>, b: &Component<'_>) -> bool {
    #[cfg(target_os = "windows")]
    {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    }
    #[cfg(not(target_os = "windows"))]
    {
        a == b
    }
}

/// Pre-open validation of a scan root BEFORE any directory enumeration or canonicalization.
pub fn validate_scan_root(path: &Path) -> Result<PathBuf, ScanError> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(ScanError::InvalidRoot(
            "Folder path is empty or contains invalid characters.".to_string(),
        ));
    }
    if is_unc_or_device_path_str(&raw) {
        return Err(ScanError::InvalidRoot(
            "Network shares (UNC paths), raw device paths, and remote file URIs are blocked."
                .to_string(),
        ));
    }
    if has_ntfs_ads_colon(path) {
        return Err(ScanError::InvalidRoot(
            "NTFS alternate data stream colons are not allowed.".to_string(),
        ));
    }
    if symlink_targets_unc(path) {
        return Err(ScanError::InvalidRoot(
            "Path traverses a symbolic link or junction targeting a network/device location."
                .to_string(),
        ));
    }

    let os_path = to_os_scan_path(path);
    let pre_meta = std::fs::symlink_metadata(&os_path)
        .map_err(|e| ScanError::Io(format!("Unable to read metadata: {e}")))?;
    if is_symlink_or_reparse_path(&os_path, &pre_meta) {
        return Err(ScanError::SymlinkRoot(
            "Scanning a symbolic link or NTFS junction root is blocked.".to_string(),
        ));
    }
    if !pre_meta.file_type().is_dir() {
        return Err(ScanError::NotADirectory(
            "The selected path is not a directory.".to_string(),
        ));
    }

    let canon = canonical_local_path(&os_path).map_err(|_| {
        ScanError::InvalidRoot("Canonical path resolved outside local storage.".into())
    })?;
    let canon_os = to_os_scan_path(&canon);
    let post_meta = std::fs::symlink_metadata(&canon_os)
        .map_err(|e| ScanError::Io(format!("Unable to verify canonical folder: {e}")))?;
    if is_symlink_or_reparse_path(&canon_os, &post_meta) {
        return Err(ScanError::SymlinkRoot(
            "Canonical root is a symbolic link or reparse point.".to_string(),
        ));
    }
    if !post_meta.file_type().is_dir() {
        return Err(ScanError::NotADirectory(
            "The canonical path is not a directory.".to_string(),
        ));
    }

    Ok(canon)
}

fn extract_extension(name: &str) -> String {
    let p = Path::new(name);
    p.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

fn root_display_name(root: &Path) -> String {
    if let Some(name) = root.file_name().and_then(|n| n.to_str()) {
        if !name.is_empty() {
            return strip_bidi_controls(name);
        }
    }
    strip_bidi_controls(&root.to_string_lossy())
}

struct PendingEntry {
    name_raw: String,
    kind: EntryKind,
    own_size: u64,
    ext: String,
    path_for_recurse: Option<PathBuf>,
    depth: usize,
}

struct WorkQueueState {
    queue: VecDeque<(u32, PathBuf, usize)>,
    active_workers: usize,
    done: bool,
    cancelled: bool,
}

struct SharedScanState {
    work: Mutex<WorkQueueState>,
    cv: Condvar,
    nodes: Mutex<Vec<DirNode>>,
    scanned_files: AtomicU64,
    scanned_dirs: AtomicU64,
    total_bytes: AtomicU64,
    skipped_links: AtomicU64,
    skipped_errors: AtomicU64,
    node_count: AtomicUsize,
    capped: AtomicBool,
}

/// Scans `root` synchronously using a confined parallel worker pool without following
/// symlinks or disallowed Windows reparse points. Cancels immediately when
/// `active_gen.load(Ordering::Relaxed) != my_gen`.
pub fn scan_directory_with_progress<F>(
    root: &Path,
    active_gen: Arc<AtomicU64>,
    my_gen: u64,
    on_progress: F,
) -> Result<DirTree, ScanError>
where
    F: Fn(ScanStats) + Send + Sync + 'static,
{
    let start = Instant::now();
    let canon_root = validate_scan_root(root)?;
    if active_gen.load(Ordering::Relaxed) != my_gen {
        return Err(ScanError::Cancelled);
    }

    let root_name_raw = canon_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| canon_root.to_string_lossy().into_owned());
    let root_has_bidi = contains_bidi_control(&root_name_raw);
    let root_name_display = root_display_name(&canon_root);
    let root_display = strip_bidi_controls(&canon_root.to_string_lossy());

    let root_node = DirNode {
        id: 0,
        parent: None,
        name_raw: root_name_raw,
        name_display: root_name_display,
        has_bidi: root_has_bidi,
        kind: EntryKind::Dir,
        own_size: 0,
        total_size: 0,
        file_count: 0,
        dir_count: 0,
        ext: String::new(),
        children: Vec::new(),
    };

    let mut initial_queue = VecDeque::new();
    initial_queue.push_back((0u32, canon_root.clone(), 0usize));

    let shared = Arc::new(SharedScanState {
        work: Mutex::new(WorkQueueState {
            queue: initial_queue,
            active_workers: 0,
            done: false,
            cancelled: false,
        }),
        cv: Condvar::new(),
        nodes: Mutex::new(vec![root_node]),
        scanned_files: AtomicU64::new(0),
        scanned_dirs: AtomicU64::new(0),
        total_bytes: AtomicU64::new(0),
        skipped_links: AtomicU64::new(0),
        skipped_errors: AtomicU64::new(0),
        node_count: AtomicUsize::new(1),
        capped: AtomicBool::new(false),
    });

    let progress_cb = Arc::new(on_progress);
    let last_emit = Arc::new(Mutex::new(Instant::now()));

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(2, 4);

    let mut handles = Vec::with_capacity(worker_count);
    for idx in 0..worker_count {
        let state = Arc::clone(&shared);
        let gen_ref = Arc::clone(&active_gen);
        let cb = Arc::clone(&progress_cb);
        let emit_ts = Arc::clone(&last_emit);
        let handle = std::thread::Builder::new()
            .name(format!("caeldir-scan-{idx}"))
            .spawn(move || {
                loop {
                    if gen_ref.load(Ordering::Relaxed) != my_gen {
                        let mut guard = state.work.lock().unwrap_or_else(|e| e.into_inner());
                        guard.cancelled = true;
                        guard.done = true;
                        state.cv.notify_all();
                        return;
                    }

                    let (dir_id, dir_path, depth) = {
                        let mut guard = state.work.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if guard.cancelled || guard.done {
                                return;
                            }
                            if let Some(item) = guard.queue.pop_front() {
                                guard.active_workers += 1;
                                break item;
                            }
                            if guard.active_workers == 0 {
                                guard.done = true;
                                state.cv.notify_all();
                                return;
                            }
                            let (g, _) = state
                                .cv
                                .wait_timeout(guard, Duration::from_millis(50))
                                .unwrap_or_else(|e| e.into_inner());
                            guard = g;
                            if gen_ref.load(Ordering::Relaxed) != my_gen {
                                guard.cancelled = true;
                                guard.done = true;
                                state.cv.notify_all();
                                return;
                            }
                        }
                    };

                    let os_dir = to_os_scan_path(&dir_path);
                    let mut pending = Vec::new();
                    let mut local_files = 0u64;
                    let mut local_dirs = 0u64;
                    let mut local_bytes = 0u64;
                    let mut local_links = 0u64;
                    let mut local_errors = 0u64;

                    match std::fs::read_dir(&os_dir) {
                        Ok(read_dir) => {
                            for entry_res in read_dir {
                                if gen_ref.load(Ordering::Relaxed) != my_gen {
                                    break;
                                }
                                let Ok(entry) = entry_res else {
                                    local_errors += 1;
                                    continue;
                                };
                                let file_name = entry.file_name();
                                let name_raw = file_name.to_string_lossy().into_owned();
                                // Build entry path from logical `dir_path` so verbatim prefix
                                // never leaks into stored paths while `to_os_scan_path` handles
                                // long paths on Windows.
                                let child_path = dir_path.join(&file_name);
                                let child_os = to_os_scan_path(&child_path);

                                let meta = match std::fs::symlink_metadata(&child_os) {
                                    Ok(m) => m,
                                    Err(_) => {
                                        local_errors += 1;
                                        continue;
                                    }
                                };

                                if is_symlink_or_reparse_path(&child_os, &meta) {
                                    local_links += 1;
                                    pending.push(PendingEntry {
                                        name_raw,
                                        kind: EntryKind::SkippedLink,
                                        own_size: 0,
                                        ext: String::new(),
                                        path_for_recurse: None,
                                        depth: depth + 1,
                                    });
                                } else if meta.file_type().is_dir() {
                                    local_dirs += 1;
                                    let recurse = if depth < MAX_SCAN_DEPTH {
                                        Some(child_path)
                                    } else {
                                        local_errors += 1;
                                        None
                                    };
                                    pending.push(PendingEntry {
                                        name_raw,
                                        kind: EntryKind::Dir,
                                        own_size: 0,
                                        ext: String::new(),
                                        path_for_recurse: recurse,
                                        depth: depth + 1,
                                    });
                                } else if meta.file_type().is_file() {
                                    let sz = meta.len();
                                    local_files += 1;
                                    local_bytes = local_bytes.saturating_add(sz);
                                    let ext = extract_extension(&name_raw);
                                    pending.push(PendingEntry {
                                        name_raw,
                                        kind: EntryKind::File,
                                        own_size: sz,
                                        ext,
                                        path_for_recurse: None,
                                        depth: depth + 1,
                                    });
                                }
                            }
                        }
                        Err(_) => {
                            local_errors += 1;
                        }
                    }

                    state
                        .scanned_files
                        .fetch_add(local_files, Ordering::Relaxed);
                    state.scanned_dirs.fetch_add(local_dirs, Ordering::Relaxed);
                    state.total_bytes.fetch_add(local_bytes, Ordering::Relaxed);
                    state
                        .skipped_links
                        .fetch_add(local_links, Ordering::Relaxed);
                    state
                        .skipped_errors
                        .fetch_add(local_errors, Ordering::Relaxed);

                    let mut subdirs_to_push = Vec::new();
                    if !pending.is_empty() && gen_ref.load(Ordering::Relaxed) == my_gen {
                        let mut nodes_guard = state.nodes.lock().unwrap_or_else(|e| e.into_inner());
                        let mut child_ids = Vec::with_capacity(pending.len());
                        for item in pending {
                            if nodes_guard.len() >= MAX_SCAN_NODES
                                || nodes_guard.len() >= u32::MAX as usize
                            {
                                state.capped.store(true, Ordering::Relaxed);
                                break;
                            }
                            let id = nodes_guard.len() as u32;
                            let has_bidi = contains_bidi_control(&item.name_raw);
                            let name_display = strip_bidi_controls(&item.name_raw);
                            nodes_guard.push(DirNode {
                                id,
                                parent: Some(dir_id),
                                name_raw: item.name_raw,
                                name_display,
                                has_bidi,
                                kind: item.kind,
                                own_size: item.own_size,
                                total_size: item.own_size,
                                file_count: u64::from(item.kind == EntryKind::File),
                                dir_count: 0,
                                ext: item.ext,
                                children: Vec::new(),
                            });
                            child_ids.push(id);
                            if let Some(sub_path) = item.path_for_recurse {
                                subdirs_to_push.push((id, sub_path, item.depth));
                            }
                        }
                        if let Some(parent_node) = nodes_guard.get_mut(dir_id as usize) {
                            parent_node.children.extend(child_ids);
                        }
                        state.node_count.store(nodes_guard.len(), Ordering::Relaxed);
                    }

                    // Emit throttled progress update.
                    let should_emit = emit_ts.lock().ok().is_some_and(|mut t| {
                        if t.elapsed() >= Duration::from_millis(80) {
                            *t = Instant::now();
                            true
                        } else {
                            false
                        }
                    });
                    if should_emit && gen_ref.load(Ordering::Relaxed) == my_gen {
                        cb(ScanStats {
                            scanned_files: state.scanned_files.load(Ordering::Relaxed),
                            scanned_dirs: state.scanned_dirs.load(Ordering::Relaxed),
                            total_bytes: state.total_bytes.load(Ordering::Relaxed),
                            skipped_links: state.skipped_links.load(Ordering::Relaxed),
                            skipped_errors: state.skipped_errors.load(Ordering::Relaxed),
                            elapsed_ms: start.elapsed().as_millis() as u64,
                        });
                    }

                    let mut work_guard = state.work.lock().unwrap_or_else(|e| e.into_inner());
                    for sub in subdirs_to_push {
                        work_guard.queue.push_back(sub);
                    }
                    work_guard.active_workers = work_guard.active_workers.saturating_sub(1);
                    if work_guard.queue.is_empty() && work_guard.active_workers == 0 {
                        work_guard.done = true;
                    }
                    state.cv.notify_all();
                }
            });
        if let Ok(h) = handle {
            handles.push(h);
        }
    }

    for h in handles {
        let _ = h.join();
    }

    if active_gen.load(Ordering::Relaxed) != my_gen
        || shared
            .work
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancelled
    {
        return Err(ScanError::Cancelled);
    }

    let mut nodes = std::mem::take(&mut *shared.nodes.lock().unwrap_or_else(|e| e.into_inner()));
    let (extensions, total_bytes, file_count, dir_count) = aggregate_tree_iterative(&mut nodes);

    let extra_err = u64::from(shared.capped.load(Ordering::Relaxed));
    let stats = ScanStats {
        scanned_files: file_count,
        scanned_dirs: dir_count,
        total_bytes,
        skipped_links: shared.skipped_links.load(Ordering::Relaxed),
        skipped_errors: shared
            .skipped_errors
            .load(Ordering::Relaxed)
            .saturating_add(extra_err),
        elapsed_ms: start.elapsed().as_millis() as u64,
    };
    progress_cb(stats);

    Ok(DirTree {
        root_path: canon_root,
        root_display,
        nodes,
        extensions,
        stats,
    })
}

/// Iterative post-order aggregation (zero recursion) computing `total_size`, `file_count`,
/// `dir_count`, and per-extension totals across the flat arena.
fn aggregate_tree_iterative(nodes: &mut [DirNode]) -> (Vec<ExtensionStat>, u64, u64, u64) {
    if nodes.is_empty() {
        return (Vec::new(), 0, 0, 0);
    }

    let mut order: Vec<u32> = Vec::with_capacity(nodes.len());
    let mut stack: Vec<u32> = vec![0];
    while let Some(id) = stack.pop() {
        order.push(id);
        let node = &nodes[id as usize];
        if node.kind == EntryKind::Dir {
            for &child in &node.children {
                stack.push(child);
            }
        }
    }

    let mut ext_map: HashMap<String, (u64, u64)> = HashMap::new();
    for node in nodes.iter() {
        if node.kind == EntryKind::File {
            let entry = ext_map.entry(node.ext.clone()).or_insert((0, 0));
            entry.0 = entry.0.saturating_add(node.own_size);
            entry.1 = entry.1.saturating_add(1);
        }
    }

    for &id in order.iter().rev() {
        let idx = id as usize;
        if nodes[idx].kind != EntryKind::Dir {
            continue;
        }
        let mut total_size = 0u64;
        let mut file_count = 0u64;
        let mut dir_count = 0u64;
        let children_len = nodes[idx].children.len();
        for c_pos in 0..children_len {
            let cid = nodes[idx].children[c_pos] as usize;
            let child = &nodes[cid];
            match child.kind {
                EntryKind::File => {
                    total_size = total_size.saturating_add(child.own_size);
                    file_count = file_count.saturating_add(1);
                }
                EntryKind::Dir => {
                    total_size = total_size.saturating_add(child.total_size);
                    file_count = file_count.saturating_add(child.file_count);
                    dir_count = dir_count.saturating_add(1 + child.dir_count);
                }
                EntryKind::SkippedLink => {}
            }
        }
        nodes[idx].total_size = total_size;
        nodes[idx].file_count = file_count;
        nodes[idx].dir_count = dir_count;
    }

    let mut extensions: Vec<ExtensionStat> = ext_map
        .into_iter()
        .map(|(ext, (total_bytes, file_count))| {
            let label = if ext.is_empty() {
                "(no ext)".to_string()
            } else {
                format!(".{}", strip_bidi_controls(&ext))
            };
            ExtensionStat {
                ext,
                label,
                total_bytes,
                file_count,
            }
        })
        .collect();
    extensions.sort_by(|a, b| {
        b.total_bytes
            .cmp(&a.total_bytes)
            .then_with(|| a.ext.cmp(&b.ext))
    });

    let root = &nodes[0];
    (extensions, root.total_size, root.file_count, root.dir_count)
}

/// Fails closed if any path component strictly below `root` down to `target` cannot be
/// inspected via `symlink_metadata` (using `to_os_scan_path` for long Windows paths) or is a
/// symbolic link / disallowed reparse point.
fn verify_no_relative_symlink_fail_closed(root: &Path, target: &Path) -> Result<(), String> {
    let Ok(rel) = target.strip_prefix(root) else {
        return Err("Target path is not beneath the scanned root folder.".to_string());
    };
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp.as_os_str());
        let os_cur = to_os_scan_path(&cur);
        let meta = std::fs::symlink_metadata(&os_cur)
            .map_err(|_| "Target path component is no longer accessible on disk.".to_string())?;
        if is_symlink_or_reparse_path(&os_cur, &meta) {
            return Err("Target path traverses a symbolic link or junction.".to_string());
        }
    }
    Ok(())
}

impl DirTree {
    pub fn node_path(&self, node_id: u32) -> Option<PathBuf> {
        let mut segments = Vec::new();
        let mut cur = Some(node_id);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if guard > self.nodes.len() {
                return None;
            }
            guard += 1;
            let node = self.nodes.get(id as usize)?;
            if node.parent.is_none() {
                break;
            }
            segments.push(node.name_raw.as_str());
            cur = node.parent;
        }
        let mut path = self.root_path.clone();
        for seg in segments.into_iter().rev() {
            path.push(seg);
        }
        Some(path)
    }

    pub fn node_path_display(&self, node_id: u32) -> Option<String> {
        self.node_path(node_id)
            .map(|p| strip_bidi_controls(&p.to_string_lossy()))
    }

    pub fn breadcrumbs(&self, dir_id: u32) -> Vec<BreadcrumbItem> {
        let mut chain = Vec::new();
        let mut cur = Some(dir_id);
        let mut guard = 0usize;
        while let Some(id) = cur {
            if guard > self.nodes.len() {
                break;
            }
            guard += 1;
            let Some(node) = self.nodes.get(id as usize) else {
                break;
            };
            chain.push(BreadcrumbItem {
                id: node.id,
                name: node.name_display.clone(),
                has_bidi: node.has_bidi,
            });
            cur = node.parent;
        }
        chain.reverse();
        chain
    }

    /// Verifies that `node_id` belongs to this `DirTree`, is NOT a `SkippedLink`, contains no
    /// symlink/reparse components below `root_path`, and resolves canonically inside `root_path`.
    pub fn validate_reveal_target(&self, node_id: u32) -> Result<PathBuf, String> {
        let node = self
            .nodes
            .get(node_id as usize)
            .ok_or_else(|| "Item no longer exists in the active scan.".to_string())?;
        if node.kind == EntryKind::SkippedLink {
            return Err("Revealing skipped symbolic links or junctions is blocked.".to_string());
        }
        let candidate = self
            .node_path(node_id)
            .ok_or_else(|| "Unable to resolve item path.".to_string())?;
        if is_unc_or_device_path_str(&candidate.to_string_lossy())
            || has_ntfs_ads_colon(&candidate)
            || symlink_targets_unc(&candidate)
        {
            return Err("Target path failed local safety checks.".to_string());
        }
        verify_no_relative_symlink_fail_closed(&self.root_path, &candidate)?;
        let os_cand = to_os_scan_path(&candidate);
        let meta = std::fs::symlink_metadata(&os_cand)
            .map_err(|_| "Target item is no longer accessible on disk.".to_string())?;
        if is_symlink_or_reparse_path(&os_cand, &meta) {
            return Err("Target item changed into a symbolic link or junction.".to_string());
        }
        let raw_canon = std::fs::canonicalize(&os_cand)
            .map_err(|_| "Unable to canonicalize target path on disk.".to_string())?;
        if is_unc_or_device_path_str(&raw_canon.to_string_lossy()) || has_ntfs_ads_colon(&raw_canon)
        {
            return Err("Target path resolved outside local storage.".to_string());
        }
        let canon = strip_verbatim(&raw_canon);
        if is_unc_or_device_path_str(&canon.to_string_lossy()) || has_ntfs_ads_colon(&canon) {
            return Err("Target path resolved outside local storage.".to_string());
        }
        if !path_is_within_root(&self.root_path, &canon) {
            return Err("Target path escaped the scanned root folder.".to_string());
        }
        Ok(canon)
    }

    pub fn query_dir(&self, req: &DirQuery) -> DirListing {
        let safe_dir_id = self
            .nodes
            .get(req.dir_id as usize)
            .filter(|n| n.kind == EntryKind::Dir)
            .map(|n| n.id)
            .unwrap_or(0);
        let dir = &self.nodes[safe_dir_id as usize];
        let dir_size = dir.total_size;
        let filter_lower = req.filter_text.trim().to_ascii_lowercase();
        let filter_ext = req
            .filter_ext
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let min_size = req.min_size.unwrap_or(0);
        let filter_active = !filter_lower.is_empty() || filter_ext.is_some() || min_size > 0;

        let mut expanded_set = HashSet::with_capacity(req.expanded_ids.len().min(MAX_EXPANDED_IDS));
        for &id in &req.expanded_ids {
            if expanded_set.len() >= MAX_EXPANDED_IDS {
                break;
            }
            if self
                .nodes
                .get(id as usize)
                .is_some_and(|n| n.kind == EntryKind::Dir)
            {
                expanded_set.insert(id);
            }
        }

        let is_visible_basic = |node: &DirNode| req.show_hidden || !node.name_raw.starts_with('.');
        let matches_filter = |child: &DirNode| -> bool {
            if !is_visible_basic(child) {
                return false;
            }
            if min_size > 0 && child.total_size < min_size {
                return false;
            }
            if let Some(ref wanted_ext) = filter_ext {
                if child.kind != EntryKind::File {
                    return false;
                }
                if wanted_ext == "__none__" {
                    if !child.ext.is_empty() {
                        return false;
                    }
                } else if child.ext != *wanted_ext {
                    return false;
                }
            }
            if !filter_lower.is_empty() {
                let name_d = child.name_display.to_lowercase();
                let name_r = child.name_raw.to_lowercase();
                let ext_match = !child.ext.is_empty() && child.ext.contains(&filter_lower);
                if !name_d.contains(&filter_lower) && !name_r.contains(&filter_lower) && !ext_match
                {
                    return false;
                }
            }
            true
        };

        let sort_siblings = |items: &mut Vec<&DirNode>| {
            items.sort_by(|a, b| {
                let ord = match req.sort_col {
                    SortColumn::Name => a
                        .name_display
                        .to_lowercase()
                        .cmp(&b.name_display.to_lowercase()),
                    SortColumn::Size | SortColumn::Percent => a.total_size.cmp(&b.total_size),
                    SortColumn::Files => a.file_count.cmp(&b.file_count),
                    SortColumn::Type => type_sort_key(a).cmp(type_sort_key(b)),
                };
                let directed = match req.sort_dir {
                    SortDirection::Asc => ord,
                    SortDirection::Desc => ord.reverse(),
                };
                directed
                    .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
                    .then_with(|| {
                        a.name_display
                            .to_lowercase()
                            .cmp(&b.name_display.to_lowercase())
                    })
                    .then_with(|| a.id.cmp(&b.id))
            });
        };

        // Direct matching children drive the treemap so expanding rows never double-counts bytes.
        let direct_matching: Vec<&DirNode> = dir
            .children
            .iter()
            .filter_map(|&cid| self.nodes.get(cid as usize))
            .filter(|c| matches_filter(c))
            .collect();

        let treemap_inputs: Vec<TreemapInput> = direct_matching
            .iter()
            .filter(|c| c.kind != EntryKind::SkippedLink && c.total_size > 0)
            .map(|c| TreemapInput {
                id: c.id,
                label: c.name_display.clone(),
                size: c.total_size,
                is_dir: c.kind == EntryKind::Dir,
                file_count: c.file_count,
                has_bidi: c.has_bidi,
            })
            .collect();
        let treemap_cap = if req.treemap_max_tiles == 0 {
            24
        } else {
            req.treemap_max_tiles
        };
        let treemap = compute_squarified_treemap(&treemap_inputs, treemap_cap);

        // Iterative DFS visible-tree projection (zero recursion) with defensive visited set.
        let mut projected: Vec<(&DirNode, u16, bool, bool)> = Vec::new();
        let mut visited: HashSet<u32> = HashSet::new();
        visited.insert(safe_dir_id);

        let collect_sorted_children = |parent: &DirNode| -> Vec<&DirNode> {
            let mut kids: Vec<&DirNode> = parent
                .children
                .iter()
                .filter_map(|&cid| self.nodes.get(cid as usize))
                .filter(|c| {
                    if filter_active {
                        matches_filter(c)
                            || (c.kind == EntryKind::Dir
                                && is_visible_basic(c)
                                && expanded_set.contains(&c.id))
                    } else {
                        is_visible_basic(c)
                    }
                })
                .collect();
            sort_siblings(&mut kids);
            kids
        };

        let mut stack: Vec<(&DirNode, u16)> = Vec::new();
        let initial_kids = collect_sorted_children(dir);
        for child in initial_kids.into_iter().rev() {
            stack.push((child, 0));
        }

        while let Some((node, depth)) = stack.pop() {
            if !visited.insert(node.id) {
                continue;
            }
            let has_children = node.kind == EntryKind::Dir
                && node
                    .children
                    .iter()
                    .filter_map(|&gc| self.nodes.get(gc as usize))
                    .any(is_visible_basic);
            let is_expanded =
                node.kind == EntryKind::Dir && has_children && expanded_set.contains(&node.id);

            let mut expanded_kids = if is_expanded {
                collect_sorted_children(node)
            } else {
                Vec::new()
            };

            if filter_active && !matches_filter(node) && expanded_kids.is_empty() {
                continue;
            }

            projected.push((node, depth, is_expanded, has_children));

            if is_expanded {
                let next_depth = depth.saturating_add(1);
                for child in expanded_kids.drain(..).rev() {
                    if !visited.contains(&child.id) {
                        stack.push((child, next_depth));
                    }
                }
            }
        }

        if filter_active && !projected.is_empty() {
            let mut kept_rev: Vec<(&DirNode, u16, bool, bool)> =
                Vec::with_capacity(projected.len());
            for &(node, depth, is_expanded, has_children) in projected.iter().rev() {
                let has_kept_child = kept_rev.last().is_some_and(|&(_, d, _, _)| d > depth);
                if matches_filter(node) || has_kept_child {
                    kept_rev.push((node, depth, is_expanded, has_children));
                }
            }
            kept_rev.reverse();
            projected = kept_rev;
        }

        let filtered_children = projected.len();
        let limit = if req.limit == 0 {
            DEFAULT_LISTING_LIMIT
        } else {
            req.limit.min(MAX_LISTING_LIMIT)
        };
        let offset = req.offset.min(filtered_children);
        let end = offset.saturating_add(limit).min(filtered_children);
        let truncated = end < filtered_children;

        let rows = projected[offset..end]
            .iter()
            .map(|&(c, depth, is_expanded, has_children)| {
                let percent = if dir_size > 0 && c.kind != EntryKind::SkippedLink {
                    ((c.total_size as f64 / dir_size as f64) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                DirRow {
                    id: c.id,
                    parent_id: c.parent,
                    name: c.name_display.clone(),
                    has_bidi: c.has_bidi,
                    kind: c.kind,
                    size: c.total_size,
                    percent,
                    file_count: c.file_count,
                    dir_count: c.dir_count,
                    ext: c.ext.clone(),
                    type_label: format_type_label(c),
                    depth,
                    is_expanded,
                    has_children,
                }
            })
            .collect();

        DirListing {
            dir_id: safe_dir_id,
            parent_id: dir.parent,
            dir_path_display: self
                .node_path_display(safe_dir_id)
                .unwrap_or_else(|| self.root_display.clone()),
            dir_size,
            dir_file_count: dir.file_count,
            dir_dir_count: dir.dir_count,
            breadcrumbs: self.breadcrumbs(safe_dir_id),
            rows,
            total_children: dir.children.len(),
            filtered_children,
            offset,
            truncated,
            treemap,
        }
    }
}

fn kind_rank(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Dir => 0,
        EntryKind::File => 1,
        EntryKind::SkippedLink => 2,
    }
}

fn type_sort_key(node: &DirNode) -> &str {
    match node.kind {
        EntryKind::Dir => "0:folder",
        EntryKind::SkippedLink => "2:link",
        EntryKind::File => {
            if node.ext.is_empty() {
                "1:file"
            } else {
                &node.ext
            }
        }
    }
}

fn format_type_label(node: &DirNode) -> String {
    match node.kind {
        EntryKind::Dir => "Folder".to_string(),
        EntryKind::SkippedLink => "Skipped link".to_string(),
        EntryKind::File => {
            if node.ext.is_empty() {
                "File".to_string()
            } else {
                format!(".{}", strip_bidi_controls(&node.ext))
            }
        }
    }
}
