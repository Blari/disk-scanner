use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use rayon::prelude::*;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
    WIN32_FIND_DATAW,
};

use crate::scanner::ScanProgress;
use crate::tree::{NodeId, ScanTree};
use crate::win_api;

struct TempDir {
    name: String,
    subdirs: Vec<TempDir>,
    files: Vec<(String, u64)>,
    total_size: u64,
    total_files: u64,
}

fn to_extended_search_pattern(dir: &Path) -> Vec<u16> {
    let raw = dir.to_string_lossy();
    let trimmed = raw.trim_end_matches('\\');
    let extended = if trimmed.starts_with(r"\\?\") {
        format!(r"{}\*", trimmed)
    } else if let Some(unc) = trimmed.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{}\*", unc)
    } else {
        format!(r"\\?\{}\*", trimmed)
    };
    extended.encode_utf16().chain(std::iter::once(0)).collect()
}

fn scan_dir_recursive(path: &Path, name: String, progress: &ScanProgress) -> Option<TempDir> {
    if progress.is_cancelled() {
        return None;
    }

    let pattern = to_extended_search_pattern(path);
    let mut find_data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            &mut find_data as *mut _ as *mut _,
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };

    if handle == INVALID_HANDLE_VALUE {
        return Some(TempDir {
            name,
            subdirs: Vec::new(),
            files: Vec::new(),
            total_size: 0,
            total_files: 0,
        });
    }

    let mut sub_paths: Vec<(PathBuf, String)> = Vec::new();
    let mut files: Vec<(String, u64)> = Vec::new();
    let mut own_size: u64 = 0;
    let mut own_files: u64 = 0;

    loop {
        if progress.is_cancelled() {
            unsafe { FindClose(handle) };
            return None;
        }

        let name_len = find_data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(find_data.cFileName.len());
        let name_slice = &find_data.cFileName[..name_len];

        // Skip "." and ".."
        let is_dot = (name_len == 1 && name_slice[0] == b'.' as u16)
            || (name_len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);

        if !is_dot {
            let attrs = find_data.dwFileAttributes;
            let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;

            if is_dir {
                // Skip junctions / symlinks to avoid infinite loops and double counting
                if !is_reparse {
                    let entry_name = String::from_utf16_lossy(name_slice);
                    let child_path = path.join(&entry_name);
                    sub_paths.push((child_path, entry_name));
                }
            } else {
                let size = ((find_data.nFileSizeHigh as u64) << 32) | (find_data.nFileSizeLow as u64);
                let entry_name = String::from_utf16_lossy(name_slice);
                own_size = own_size.saturating_add(size);
                own_files += 1;
                files.push((entry_name, size));
            }
        }

        let has_next = unsafe { FindNextFileW(handle, &mut find_data) };
        if has_next == 0 {
            break;
        }
    }

    unsafe { FindClose(handle) };

    if own_files > 0 {
        progress.files_scanned.fetch_add(own_files, Ordering::Relaxed);
        progress.bytes_scanned.fetch_add(own_size, Ordering::Relaxed);
    }

    let subdirs: Vec<TempDir> = if sub_paths.len() > 1 {
        sub_paths
            .into_par_iter()
            .filter_map(|(p, n)| scan_dir_recursive(&p, n, progress))
            .collect()
    } else {
        sub_paths
            .into_iter()
            .filter_map(|(p, n)| scan_dir_recursive(&p, n, progress))
            .collect()
    };

    if progress.is_cancelled() {
        return None;
    }

    let mut total_size = own_size;
    let mut total_files = own_files;
    for d in &subdirs {
        total_size = total_size.saturating_add(d.total_size);
        total_files = total_files.saturating_add(d.total_files);
    }

    Some(TempDir {
        name,
        subdirs,
        files,
        total_size,
        total_files,
    })
}

fn flatten_into_tree(tree: &mut ScanTree, parent_id: NodeId, dir: TempDir) {
    for (fname, fsize) in dir.files {
        tree.push_node(&fname, false, parent_id, fsize, 1);
    }
    for sub in dir.subdirs {
        let sub_id = tree.push_node(&sub.name, true, parent_id, sub.total_size, sub.total_files);
        flatten_into_tree(tree, sub_id, sub);
    }
}

pub fn scan_parallel(root_path: &Path, progress: &ScanProgress) -> Result<ScanTree, String> {
    let display_root = root_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.to_string_lossy().into_owned());

    let is_drive_root = {
        let s = root_path.to_string_lossy();
        let b = s.as_bytes();
        b.len() >= 2
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (s.len() == 2 || s[2..] == *"\\" || s[2..] == *"/")
    };

    let (cap, free) = if is_drive_root {
        match win_api::get_drive_space(root_path) {
            Some((t, f)) => (Some(t), Some(f)),
            None => (None, None),
        }
    } else {
        (None, None)
    };

    let root_temp = scan_dir_recursive(root_path, display_root.clone(), progress)
        .ok_or_else(|| "Сканирование отменено".to_string())?;

    let mut tree = ScanTree::new(root_path.to_path_buf(), display_root, cap, free, false);
    let root_id = tree.root;
    tree.nodes[root_id as usize].size = root_temp.total_size;
    tree.nodes[root_id as usize].file_count = root_temp.total_files;
    flatten_into_tree(&mut tree, root_id, root_temp);
    tree.sort_all_children();
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_parallel_own_src() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let progress = ScanProgress::new();
        let tree = scan_parallel(&src_dir, &progress).expect("scan_parallel failed");
        let root = tree.node(tree.root);
        assert!(root.file_count >= 9, "expected >= 9 source files, got {}", root.file_count);
        assert!(root.size > 10_000, "expected > 10 KB of source code, got {}", root.size);
    }
}

