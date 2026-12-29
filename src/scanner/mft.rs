use std::path::PathBuf;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, SetFilePointerEx, FILE_BEGIN, FILE_FLAG_SEQUENTIAL_SCAN,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::scanner::ScanProgress;
use crate::tree::{NodeId, ScanTree, NO_NODE};
use crate::win_api;

const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;

const NTFS_ROOT_RECORD: usize = 5;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct NtfsVolumeDataBuffer {
    volume_serial_number: i64,
    number_sectors: i64,
    total_clusters: i64,
    free_clusters: i64,
    total_reserved: i64,
    bytes_per_sector: u32,
    bytes_per_cluster: u32,
    bytes_per_file_record_segment: u32,
    clusters_per_file_record_segment: u32,
    mft_valid_data_length: i64,
    mft_start_lcn: i64,
    mft2_start_lcn: i64,
    mft_zone_start: i64,
    mft_zone_end: i64,
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[inline]
fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

/// Apply NTFS Update Sequence Array (USA) fixup in-place to an MFT record.
fn apply_usa_fixup(record: &mut [u8], bytes_per_sector: usize) -> bool {
    if record.len() < 48 || &record[0..4] != b"FILE" {
        return false;
    }
    let usa_off = read_u16(record, 4) as usize;
    let usa_count = read_u16(record, 6) as usize;
    if usa_count < 2 || usa_off + usa_count * 2 > record.len() {
        return false;
    }
    let usn = read_u16(record, usa_off);
    let sectors = usa_count - 1;
    for i in 0..sectors {
        let sector_end = (i + 1) * bytes_per_sector;
        if sector_end > record.len() {
            break;
        }
        let fixup_pos = usa_off + 2 + i * 2;
        let actual_usn = read_u16(record, sector_end - 2);
        if actual_usn != usn {
            return false;
        }
        record[sector_end - 2] = record[fixup_pos];
        record[sector_end - 1] = record[fixup_pos + 1];
    }
    true
}

/// Decode NTFS non-resident data runs into `(Option<lcn>, cluster_count)` pairs.
fn decode_data_runs(attr: &[u8], mapping_offset: usize) -> Vec<(Option<u64>, u64)> {
    let mut runs = Vec::new();
    let mut pos = mapping_offset;
    let mut current_lcn: i64 = 0;

    while pos < attr.len() {
        let header = attr[pos];
        if header == 0 {
            break;
        }
        pos += 1;
        let len_bytes = (header & 0x0F) as usize;
        let off_bytes = ((header >> 4) & 0x0F) as usize;
        if len_bytes == 0 || len_bytes > 8 || off_bytes > 8 || pos + len_bytes + off_bytes > attr.len()
        {
            break;
        }
        let mut run_len: u64 = 0;
        for i in 0..len_bytes {
            run_len |= (attr[pos + i] as u64) << (8 * i);
        }
        pos += len_bytes;

        if off_bytes == 0 {
            runs.push((None, run_len));
        } else {
            let mut delta: i64 = 0;
            for i in 0..off_bytes {
                delta |= (attr[pos + i] as i64) << (8 * i);
            }
            let shift = 64 - off_bytes * 8;
            delta = (delta << shift) >> shift;
            pos += off_bytes;
            current_lcn = current_lcn.wrapping_add(delta);
            if current_lcn >= 0 {
                runs.push((Some(current_lcn as u64), run_len));
            } else {
                runs.push((None, run_len));
            }
        }
    }
    runs
}

fn read_volume_at(handle: HANDLE, byte_offset: u64, buf: &mut [u8]) -> Result<usize, String> {
    let mut new_pos: i64 = 0;
    let seek_ok = unsafe { SetFilePointerEx(handle, byte_offset as i64, &mut new_pos, FILE_BEGIN) };
    if seek_ok == 0 {
        return Err("SetFilePointerEx failed".to_string());
    }
    let mut bytes_read: u32 = 0;
    let ok = unsafe {
        ReadFile(
            handle,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut bytes_read,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err("ReadFile failed on volume".to_string());
    }
    Ok(bytes_read as usize)
}

/// Extract ordered `(starting_vcn, runs)` for `$MFT` `$DATA` from an MFT record.
fn extract_mft_data_runs(record: &[u8]) -> (Vec<(u64, Vec<(Option<u64>, u64)>)>, Option<Vec<u8>>) {
    let mut vcn_runs = Vec::new();
    let mut attr_list_data: Option<Vec<u8>> = None;

    let mut pos = read_u16(record, 20) as usize;
    while pos + 16 <= record.len() {
        let attr_type = read_u32(record, pos);
        if attr_type == ATTR_END || attr_type == 0 {
            break;
        }
        let attr_len = read_u32(record, pos + 4) as usize;
        if attr_len < 16 || pos + attr_len > record.len() {
            break;
        }
        let attr = &record[pos..pos + attr_len];
        let non_resident = attr[8];
        let name_len = attr[9];

        if attr_type == ATTR_DATA && name_len == 0 && non_resident != 0 && attr.len() >= 64 {
            let starting_vcn = read_u64(attr, 16);
            let run_off = read_u16(attr, 32) as usize;
            let runs = decode_data_runs(attr, run_off);
            vcn_runs.push((starting_vcn, runs));
        } else if attr_type == ATTR_ATTRIBUTE_LIST {
            if non_resident == 0 && attr.len() >= 24 {
                let val_len = read_u32(attr, 16) as usize;
                let val_off = read_u16(attr, 20) as usize;
                if val_off + val_len <= attr.len() {
                    attr_list_data = Some(attr[val_off..val_off + val_len].to_vec());
                }
            }
        }

        pos += attr_len;
    }

    (vcn_runs, attr_list_data)
}

/// Resolve all physical cluster runs of `$MFT`, including when `$MFT` has an `$ATTRIBUTE_LIST`.
fn resolve_mft_runs(
    handle: HANDLE,
    vol: &NtfsVolumeDataBuffer,
) -> Result<Vec<(Option<u64>, u64)>, String> {
    let bps = vol.bytes_per_sector as usize;
    let bpc = vol.bytes_per_cluster as u64;
    let rec_size = vol.bytes_per_file_record_segment as usize;
    let read_align = bpc.max(rec_size as u64) as usize;

    let mut rec0_buf = vec![0u8; read_align];
    let n = read_volume_at(handle, (vol.mft_start_lcn as u64) * bpc, &mut rec0_buf)?;
    if n < rec_size {
        return Err("Failed to read MFT Record 0".to_string());
    }
    let rec0 = &mut rec0_buf[..rec_size];
    if !apply_usa_fixup(rec0, bps) {
        return Err("MFT Record 0 fixup failed".to_string());
    }

    let (mut all_vcn_runs, attr_list_opt) = extract_mft_data_runs(rec0);

    // Handle fragmented $MFT with resident $ATTRIBUTE_LIST pointing to extension records
    if let Some(attr_list) = attr_list_opt {
        // Need initial run to locate extension records (almost always inside the first MFT run)
        let mut ext_records: Vec<u64> = Vec::new();
        let mut p = 0;
        while p + 26 <= attr_list.len() {
            let atype = read_u32(&attr_list, p);
            let rlen = read_u16(&attr_list, p + 4) as usize;
            let nlen = attr_list[p + 6];
            if rlen < 26 || p + rlen > attr_list.len() {
                break;
            }
            if atype == ATTR_DATA && nlen == 0 {
                let fref = read_u64(&attr_list, p + 16) & 0x0000_FFFF_FFFF_FFFF;
                if fref != 0 && !ext_records.contains(&fref) {
                    ext_records.push(fref);
                }
            }
            p += rlen;
        }

        // Map record index via the first known MFT runs (or MftStartLcn directly)
        if !ext_records.is_empty() {
            all_vcn_runs.sort_by_key(|(vcn, _)| *vcn);
            let bootstrap_runs: Vec<(Option<u64>, u64)> = if !all_vcn_runs.is_empty() {
                all_vcn_runs.iter().flat_map(|(_, r)| r.clone()).collect()
            } else {
                // Assume contiguous start for locating the extension record (typically record < 100)
                vec![(Some(vol.mft_start_lcn as u64), 64)]
            };

            let mut ext_buf = vec![0u8; read_align];
            for ext_idx in ext_records {
                let byte_in_mft = ext_idx * rec_size as u64;
                if let Some(phys_off) = mft_offset_to_volume_offset(&bootstrap_runs, bpc, byte_in_mft)
                {
                    let aligned_off = (phys_off / bps as u64) * bps as u64;
                    let delta = (phys_off - aligned_off) as usize;
                    if delta + rec_size <= ext_buf.len()
                        && read_volume_at(handle, aligned_off, &mut ext_buf).is_ok()
                    {
                        let slice = &mut ext_buf[delta..delta + rec_size];
                        if apply_usa_fixup(slice, bps) {
                            let (mut more, _) = extract_mft_data_runs(slice);
                            all_vcn_runs.append(&mut more);
                        }
                    }
                }
            }
        }
    }

    if all_vcn_runs.is_empty() {
        return Err("No $DATA runs found in MFT Record 0".to_string());
    }

    all_vcn_runs.sort_by_key(|(vcn, _)| *vcn);
    all_vcn_runs.dedup_by_key(|(vcn, _)| *vcn);

    let flat_runs: Vec<(Option<u64>, u64)> = all_vcn_runs
        .into_iter()
        .flat_map(|(_, runs)| runs)
        .collect();
    Ok(flat_runs)
}

fn mft_offset_to_volume_offset(
    runs: &[(Option<u64>, u64)],
    bpc: u64,
    mft_byte_offset: u64,
) -> Option<u64> {
    let mut cur_mft_byte: u64 = 0;
    for &(lcn_opt, clusters) in runs {
        let run_bytes = clusters * bpc;
        if mft_byte_offset < cur_mft_byte + run_bytes {
            let lcn = lcn_opt?;
            let within = mft_byte_offset - cur_mft_byte;
            return Some(lcn * bpc + within);
        }
        cur_mft_byte += run_bytes;
    }
    None
}

#[derive(Default)]
struct MftEntry {
    parent: u32,
    name_offset: u32,
    name_len: u16,
    /// Namespace priority: 3 (Win32&DOS) or 1 (Win32) > 0 (POSIX) > 2 (DOS-only)
    name_priority: u8,
    flags: u8,
    size: u64,
}

const ENTRY_IN_USE: u8 = 1 << 0;
const ENTRY_IS_DIR: u8 = 1 << 1;

fn namespace_priority(ns: u8) -> u8 {
    match ns {
        1 | 3 => 3, // Win32 / Win32&DOS (preferred)
        0 => 2,     // POSIX
        2 => 1,     // DOS 8.3 fallback
        _ => 0,
    }
}

pub fn scan_ntfs_mft(drive_letter: char, progress: &ScanProgress) -> Result<ScanTree, String> {
    let vol_path = format!(r"\\.\{}:", drive_letter);
    let wide_vol = win_api::str_to_wide_null(&vol_path);

    let handle = unsafe {
        CreateFileW(
            wide_vol.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_SEQUENTIAL_SCAN,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err("Нет доступа к raw NTFS тому (требуются права администратора)".to_string());
    }
    let _guard = HandleGuard(handle);

    let mut vol_data = NtfsVolumeDataBuffer::default();
    let mut returned: u32 = 0;
    let io_ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_GET_NTFS_VOLUME_DATA,
            std::ptr::null(),
            0,
            &mut vol_data as *mut _ as *mut _,
            std::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if io_ok == 0 || vol_data.bytes_per_file_record_segment == 0 || vol_data.bytes_per_cluster == 0
    {
        return Err("FSCTL_GET_NTFS_VOLUME_DATA failed".to_string());
    }

    let bps = vol_data.bytes_per_sector as usize;
    let bpc = vol_data.bytes_per_cluster as u64;
    let rec_size = vol_data.bytes_per_file_record_segment as usize;
    let mft_valid_len = vol_data.mft_valid_data_length.max(0) as u64;
    let total_records = (mft_valid_len / rec_size as u64) as usize;
    if total_records < 16 || total_records > 50_000_000 {
        return Err("Unexpected MFT record count".to_string());
    }

    let runs = resolve_mft_runs(handle, &vol_data)?;

    let mut entries: Vec<MftEntry> = Vec::with_capacity(total_records);
    entries.resize_with(total_records, MftEntry::default);
    let mut names_slab = String::with_capacity(total_records * 18);

    // 2 MB chunk buffer aligned to bytes_per_cluster
    let chunk_clusters = (2 * 1024 * 1024 / bpc).max(1);
    let chunk_bytes = (chunk_clusters * bpc) as usize;
    let mut buf = vec![0u8; chunk_bytes];

    let mut current_record_idx: usize = 0;
    let mut files_counter: u64 = 0;
    let mut bytes_counter: u64 = 0;

    'outer: for (lcn_opt, run_clusters) in runs {
        if current_record_idx >= total_records {
            break;
        }
        let Some(start_lcn) = lcn_opt else {
            let skipped_records = ((run_clusters * bpc) / rec_size as u64) as usize;
            current_record_idx = current_record_idx.saturating_add(skipped_records);
            continue;
        };

        let mut remaining_clusters = run_clusters;
        let mut cur_lcn = start_lcn;

        while remaining_clusters > 0 && current_record_idx < total_records {
            if progress.is_cancelled() {
                return Err("Сканирование отменено".to_string());
            }

            let to_read_clusters = remaining_clusters.min(chunk_clusters);
            let to_read_bytes = (to_read_clusters * bpc) as usize;
            let got = read_volume_at(handle, cur_lcn * bpc, &mut buf[..to_read_bytes])?;
            let recs_in_chunk = got / rec_size;

            for i in 0..recs_in_chunk {
                let rec_idx = current_record_idx + i;
                if rec_idx >= total_records {
                    break 'outer;
                }
                let rec = &mut buf[i * rec_size..(i + 1) * rec_size];
                if &rec[0..4] != b"FILE" {
                    continue;
                }
                let flags = read_u16(rec, 22);
                if (flags & 0x0001) == 0 {
                    continue; // Not in use
                }
                if !apply_usa_fixup(rec, bps) {
                    continue;
                }

                let is_dir = (flags & 0x0002) != 0;
                let base_ref = (read_u64(rec, 32) & 0x0000_FFFF_FFFF_FFFF) as usize;
                let target_idx = if base_ref == 0 { rec_idx } else { base_ref };
                if target_idx >= total_records {
                    continue;
                }

                if base_ref == 0 {
                    entries[target_idx].flags |= ENTRY_IN_USE;
                    if is_dir {
                        entries[target_idx].flags |= ENTRY_IS_DIR;
                    }
                }

                // Walk attributes
                let mut pos = read_u16(rec, 20) as usize;
                while pos + 16 <= rec.len() {
                    let attr_type = read_u32(rec, pos);
                    if attr_type == ATTR_END || attr_type == 0 {
                        break;
                    }
                    let attr_len = read_u32(rec, pos + 4) as usize;
                    if attr_len < 16 || pos + attr_len > rec.len() {
                        break;
                    }
                    let attr = &rec[pos..pos + attr_len];
                    let non_resident = attr[8];
                    let name_len = attr[9];

                    if attr_type == ATTR_FILE_NAME && non_resident == 0 && attr.len() >= 24 {
                        let val_len = read_u32(attr, 16) as usize;
                        let val_off = read_u16(attr, 20) as usize;
                        if val_len >= 66 && val_off + val_len <= attr.len() {
                            let fn_data = &attr[val_off..val_off + val_len];
                            let fn_name_len = fn_data[64] as usize;
                            let fn_ns = fn_data[65];
                            let prio = namespace_priority(fn_ns);

                            if prio > entries[target_idx].name_priority
                                && 66 + fn_name_len * 2 <= fn_data.len()
                            {
                                let parent_ref =
                                    (read_u64(fn_data, 0) & 0x0000_FFFF_FFFF_FFFF) as u32;
                                let utf16_iter = (0..fn_name_len)
                                    .map(|k| read_u16(fn_data, 66 + k * 2));
                                let name_start = names_slab.len() as u32;
                                for ch in std::char::decode_utf16(utf16_iter) {
                                    names_slab.push(ch.unwrap_or('\u{FFFD}'));
                                }
                                let byte_len = (names_slab.len() as u32 - name_start)
                                    .min(u16::MAX as u32)
                                    as u16;
                                let e = &mut entries[target_idx];
                                e.parent = parent_ref;
                                e.name_offset = name_start;
                                e.name_len = byte_len;
                                e.name_priority = prio;
                            }
                        }
                    } else if attr_type == ATTR_DATA && name_len == 0 && !is_dir {
                        // Unnamed $DATA stream
                        if non_resident == 0 && attr.len() >= 24 {
                            let val_len = read_u32(attr, 16) as u64;
                            entries[target_idx].size = entries[target_idx].size.max(val_len);
                        } else if non_resident != 0 && attr.len() >= 56 {
                            let starting_vcn = read_u64(attr, 16);
                            if starting_vcn == 0 {
                                let real_size = read_u64(attr, 48);
                                entries[target_idx].size = entries[target_idx].size.max(real_size);
                            }
                        }
                    }

                    pos += attr_len;
                }

                if base_ref == 0 && !is_dir && rec_idx >= 16 {
                    files_counter += 1;
                    bytes_counter = bytes_counter.saturating_add(entries[target_idx].size);
                }
            }

            progress.files_scanned.store(files_counter, Ordering::Relaxed);
            progress.bytes_scanned.store(bytes_counter, Ordering::Relaxed);

            current_record_idx += recs_in_chunk;
            cur_lcn += to_read_clusters;
            remaining_clusters -= to_read_clusters;
        }
    }

    if progress.is_cancelled() {
        return Err("Сканирование отменено".to_string());
    }

    // Build adjacency list from MFT entries (skipping NTFS internal metadata records 0..16 except root 5)
    let mut first_child = vec![NO_NODE; total_records];
    let mut next_sibling = vec![NO_NODE; total_records];

    for idx in 16..total_records {
        let e = &entries[idx];
        if (e.flags & ENTRY_IN_USE) == 0 || e.name_len == 0 {
            continue;
        }
        let parent = e.parent as usize;
        if parent >= total_records || parent == idx {
            continue;
        }
        // Ensure parent is root (5) or an in-use directory >= 16
        if parent != NTFS_ROOT_RECORD
            && (parent < 16 || (entries[parent].flags & (ENTRY_IN_USE | ENTRY_IS_DIR)) != (ENTRY_IN_USE | ENTRY_IS_DIR))
        {
            continue;
        }
        next_sibling[idx] = first_child[parent];
        first_child[parent] = idx as u32;
    }

    let root_str = format!("{}:\\", drive_letter);
    let root_path = PathBuf::from(&root_str);
    let (cap, free) = match win_api::get_drive_space(&root_path) {
        Some((t, f)) => (Some(t), Some(f)),
        None => (None, None),
    };

    let mut tree = ScanTree::new(root_path, root_str, cap, free, false);

    // Iterative BFS/DFS from NTFS_ROOT_RECORD (5) to copy reachable nodes into ScanTree
    let mut mft_to_tree: Vec<(usize, NodeId)> = Vec::with_capacity(65_536);
    let mut order: Vec<NodeId> = Vec::with_capacity(65_536);
    mft_to_tree.push((NTFS_ROOT_RECORD, tree.root));

    let mut visited = vec![false; total_records];
    visited[NTFS_ROOT_RECORD] = true;

    while let Some((mft_idx, tree_id)) = mft_to_tree.pop() {
        order.push(tree_id);
        let mut child = first_child[mft_idx];
        while child != NO_NODE {
            let c_idx = child as usize;
            child = next_sibling[c_idx];
            if visited[c_idx] {
                continue;
            }
            visited[c_idx] = true;
            let e = &entries[c_idx];
            let is_dir = (e.flags & ENTRY_IS_DIR) != 0;
            let n_start = e.name_offset as usize;
            let n_end = n_start + e.name_len as usize;
            let name = &names_slab[n_start..n_end];

            let cid = tree.push_node(
                name,
                is_dir,
                tree_id,
                if is_dir { 0 } else { e.size },
                if is_dir { 0 } else { 1 },
            );
            if is_dir {
                mft_to_tree.push((c_idx, cid));
            }
        }
    }

    // Bottom-up size & file_count aggregation
    for &dir_id in order.iter().rev() {
        let mut sum_size: u64 = 0;
        let mut sum_files: u64 = 0;
        let mut c = tree.nodes[dir_id as usize].first_child;
        while c != NO_NODE {
            let cn = &tree.nodes[c as usize];
            sum_size = sum_size.saturating_add(cn.size);
            sum_files = sum_files.saturating_add(cn.file_count);
            c = cn.next_sibling;
        }
        tree.nodes[dir_id as usize].size = sum_size;
        tree.nodes[dir_id as usize].file_count = sum_files;
    }

    if tree.nodes[tree.root as usize].file_count == 0 {
        return Err("MFT scan produced empty tree".to_string());
    }

    tree.sort_all_children();
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_data_runs() {
        // Run 1: len=0x10 (1 byte), off=+0x0100 (2 bytes) -> header = 0x21
        // Run 2: len=0x05 (1 byte), off=-0x0010 (1 byte signed = 0xF0) -> header = 0x11
        // Run 3: sparse len=0x04 (1 byte), off=0 -> header = 0x01
        // End: 0x00
        let raw = [0x21u8, 0x10, 0x00, 0x01, 0x11, 0x05, 0xF0, 0x01, 0x04, 0x00];
        let runs = decode_data_runs(&raw, 0);
        assert_eq!(runs, vec![(Some(0x0100), 0x10), (Some(0x00F0), 0x05), (None, 0x04)]);
    }

    #[test]
    fn test_usa_fixup() {
        let mut rec = vec![0u8; 1024];
        rec[0..4].copy_from_slice(b"FILE");
        // USA offset = 48, count = 3 (1 USN + 2 sectors)
        rec[4..6].copy_from_slice(&48u16.to_le_bytes());
        rec[6..8].copy_from_slice(&3u16.to_le_bytes());
        // USN = 0x1234, fixup0 = 0xABCD, fixup1 = 0xEFEF
        rec[48..50].copy_from_slice(&0x1234u16.to_le_bytes());
        rec[50..52].copy_from_slice(&0xABCDu16.to_le_bytes());
        rec[52..54].copy_from_slice(&0xEFEFu16.to_le_bytes());
        // Place USN at end of each 512-byte sector
        rec[510..512].copy_from_slice(&0x1234u16.to_le_bytes());
        rec[1022..1024].copy_from_slice(&0x1234u16.to_le_bytes());

        assert!(apply_usa_fixup(&mut rec, 512));
        assert_eq!(read_u16(&rec, 510), 0xABCD);
        assert_eq!(read_u16(&rec, 1022), 0xEFEF);
    }
}

