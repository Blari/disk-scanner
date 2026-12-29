use std::path::PathBuf;

pub type NodeId = u32;
pub const NO_NODE: NodeId = u32::MAX;

#[derive(Clone, Debug)]
pub struct Node {
    pub name_offset: u32,
    pub name_len: u16,
    pub flags: u8,
    pub _pad: u8,
    pub parent: NodeId,
    pub first_child: NodeId,
    pub next_sibling: NodeId,
    pub size: u64,
    pub file_count: u64,
}

const FLAG_DIR: u8 = 1 << 0;
const FLAG_DELETED: u8 = 1 << 1;

impl Node {
    #[inline]
    pub fn is_dir(&self) -> bool {
        (self.flags & FLAG_DIR) != 0
    }

    #[inline]
    pub fn is_deleted(&self) -> bool {
        (self.flags & FLAG_DELETED) != 0
    }

    #[inline]
    pub fn mark_deleted(&mut self) {
        self.flags |= FLAG_DELETED;
    }
}

#[derive(Clone, Debug)]
pub struct ScanTree {
    pub nodes: Vec<Node>,
    pub names: String,
    pub root: NodeId,
    pub root_path: PathBuf,
    pub display_root: String,
    pub total_capacity: Option<u64>,
    pub free_space: Option<u64>,
    pub is_combined: bool,
}

impl ScanTree {
    pub fn new(
        root_path: PathBuf,
        display_root: String,
        total_capacity: Option<u64>,
        free_space: Option<u64>,
        is_combined: bool,
    ) -> Self {
        let mut tree = Self {
            nodes: Vec::with_capacity(16_384),
            names: String::with_capacity(256 * 1024),
            root: 0,
            root_path,
            display_root: display_root.clone(),
            total_capacity,
            free_space,
            is_combined,
        };
        let root_id = tree.push_node(&display_root, true, NO_NODE, 0, 0);
        tree.root = root_id;
        tree
    }

    #[inline]
    pub fn push_node(
        &mut self,
        name: &str,
        is_dir: bool,
        parent: NodeId,
        size: u64,
        file_count: u64,
    ) -> NodeId {
        let offset = self.names.len() as u32;
        let truncated = if name.len() > u16::MAX as usize {
            let mut end = u16::MAX as usize;
            while !name.is_char_boundary(end) {
                end -= 1;
            }
            &name[..end]
        } else {
            name
        };
        self.names.push_str(truncated);
        let id = self.nodes.len() as NodeId;
        self.nodes.push(Node {
            name_offset: offset,
            name_len: truncated.len() as u16,
            flags: if is_dir { FLAG_DIR } else { 0 },
            _pad: 0,
            parent,
            first_child: NO_NODE,
            next_sibling: NO_NODE,
            size,
            file_count,
        });
        if parent != NO_NODE {
            let prev_first = self.nodes[parent as usize].first_child;
            self.nodes[id as usize].next_sibling = prev_first;
            self.nodes[parent as usize].first_child = id;
        }
        id
    }

    #[inline]
    pub fn name(&self, id: NodeId) -> &str {
        let n = &self.nodes[id as usize];
        let start = n.name_offset as usize;
        let end = start + n.name_len as usize;
        &self.names[start..end]
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn children(&self, id: NodeId) -> ChildIter<'_> {
        ChildIter {
            tree: self,
            cur: self.nodes[id as usize].first_child,
        }
    }

    /// Collect all non-deleted ancestor chain from root down to `id` (inclusive).
    pub fn path_chain(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = Vec::with_capacity(16);
        let mut cur = id;
        while cur != NO_NODE {
            chain.push(cur);
            cur = self.nodes[cur as usize].parent;
        }
        chain.reverse();
        chain
    }

    /// Full filesystem path for a node. Returns `None` for the virtual "Суммарно" root.
    pub fn full_path(&self, id: NodeId) -> Option<PathBuf> {
        if self.is_combined {
            if id == self.root {
                return None;
            }
            let chain = self.path_chain(id);
            if chain.len() < 2 {
                return None;
            }
            // chain[1] is the drive root node (e.g. "C:\")
            let mut p = PathBuf::from(self.name(chain[1]));
            for &nid in &chain[2..] {
                p.push(self.name(nid));
            }
            return Some(p);
        }

        if id == self.root {
            return Some(self.root_path.clone());
        }
        let chain = self.path_chain(id);
        let mut p = self.root_path.clone();
        for &nid in &chain[1..] {
            p.push(self.name(nid));
        }
        Some(p)
    }

    /// Human-readable display segments for the breadcrumb bar.
    pub fn breadcrumb_segments(&self, id: NodeId) -> Vec<(NodeId, String)> {
        let chain = self.path_chain(id);
        chain
            .into_iter()
            .map(|nid| {
                let label = if nid == self.root {
                    self.display_root.trim_end_matches('\\').to_string()
                } else {
                    self.name(nid).trim_end_matches('\\').to_string()
                };
                (nid, label)
            })
            .collect()
    }

    /// Sort every directory's children in descending order of size (iterative, zero stack overflow).
    pub fn sort_all_children(&mut self) {
        let mut scratch: Vec<NodeId> = Vec::with_capacity(64);
        for idx in 0..self.nodes.len() {
            let first = self.nodes[idx].first_child;
            if first == NO_NODE || self.nodes[first as usize].next_sibling == NO_NODE {
                continue;
            }
            scratch.clear();
            let mut cur = first;
            while cur != NO_NODE {
                scratch.push(cur);
                cur = self.nodes[cur as usize].next_sibling;
            }
            scratch.sort_unstable_by(|&a, &b| {
                let sa = self.nodes[a as usize].size;
                let sb = self.nodes[b as usize].size;
                sb.cmp(&sa)
            });
            self.nodes[idx].first_child = scratch[0];
            for w in scratch.windows(2) {
                self.nodes[w[0] as usize].next_sibling = w[1];
            }
            if let Some(&last) = scratch.last() {
                self.nodes[last as usize].next_sibling = NO_NODE;
            }
        }
    }

    /// Sort children of a single node descending by size.
    pub fn sort_node_children(&mut self, id: NodeId) {
        let first = self.nodes[id as usize].first_child;
        if first == NO_NODE || self.nodes[first as usize].next_sibling == NO_NODE {
            return;
        }
        let mut list = Vec::new();
        let mut cur = first;
        while cur != NO_NODE {
            if !self.nodes[cur as usize].is_deleted() {
                list.push(cur);
            }
            cur = self.nodes[cur as usize].next_sibling;
        }
        list.sort_unstable_by(|&a, &b| self.nodes[b as usize].size.cmp(&self.nodes[a as usize].size));
        if list.is_empty() {
            self.nodes[id as usize].first_child = NO_NODE;
            return;
        }
        self.nodes[id as usize].first_child = list[0];
        for w in list.windows(2) {
            self.nodes[w[0] as usize].next_sibling = w[1];
        }
        self.nodes[*list.last().unwrap() as usize].next_sibling = NO_NODE;
    }

    /// Mark a node deleted and propagate its size & file_count removal up to the root.
    pub fn remove_node(&mut self, id: NodeId) {
        if id == self.root || id as usize >= self.nodes.len() {
            return;
        }
        if self.nodes[id as usize].is_deleted() {
            return;
        }
        let removed_size = self.nodes[id as usize].size;
        let removed_files = self.nodes[id as usize].file_count;
        let parent = self.nodes[id as usize].parent;
        self.nodes[id as usize].mark_deleted();
        self.nodes[id as usize].size = 0;
        self.nodes[id as usize].file_count = 0;

        // Unlink from parent's child list
        if parent != NO_NODE {
            let mut prev = NO_NODE;
            let mut cur = self.nodes[parent as usize].first_child;
            while cur != NO_NODE {
                let next = self.nodes[cur as usize].next_sibling;
                if cur == id {
                    if prev == NO_NODE {
                        self.nodes[parent as usize].first_child = next;
                    } else {
                        self.nodes[prev as usize].next_sibling = next;
                    }
                    break;
                }
                prev = cur;
                cur = next;
            }
        }

        // Propagate up to root
        let mut cur = parent;
        while cur != NO_NODE {
            let n = &mut self.nodes[cur as usize];
            n.size = n.size.saturating_sub(removed_size);
            n.file_count = n.file_count.saturating_sub(removed_files);
            let p = n.parent;
            if p != NO_NODE {
                self.sort_node_children(p);
            }
            cur = p;
        }

        if let Some(free) = &mut self.free_space {
            *free = free.saturating_add(removed_size);
        }
    }

    /// Replace a directory node's subtree with a freshly scanned `ScanTree`.
    pub fn replace_subtree(&mut self, target_id: NodeId, fresh: &ScanTree) {
        if target_id as usize >= self.nodes.len() {
            return;
        }
        let old_size = self.nodes[target_id as usize].size;
        let old_files = self.nodes[target_id as usize].file_count;

        self.nodes[target_id as usize].first_child = NO_NODE;
        self.copy_children_from(target_id, fresh, fresh.root);

        let new_size = fresh.node(fresh.root).size;
        let new_files = fresh.node(fresh.root).file_count;
        self.nodes[target_id as usize].size = new_size;
        self.nodes[target_id as usize].file_count = new_files;

        // Propagate delta up to root
        let mut cur = self.nodes[target_id as usize].parent;
        while cur != NO_NODE {
            let n = &mut self.nodes[cur as usize];
            n.size = n.size.saturating_sub(old_size).saturating_add(new_size);
            n.file_count = n
                .file_count
                .saturating_sub(old_files)
                .saturating_add(new_files);
            let p = n.parent;
            self.sort_node_children(cur);
            cur = p;
        }
    }

    fn copy_children_from(&mut self, dest_parent: NodeId, src: &ScanTree, src_parent: NodeId) {
        let mut stack: Vec<(NodeId, NodeId)> = Vec::with_capacity(64);
        stack.push((dest_parent, src_parent));

        while let Some((dst_p, src_p)) = stack.pop() {
            // Collect children in reverse so pushing at head keeps sorted order
            let children: Vec<NodeId> = src.children(src_p).collect();
            for &child_id in children.iter().rev() {
                let cn = src.node(child_id);
                if cn.is_deleted() {
                    continue;
                }
                let new_id = self.push_node(
                    src.name(child_id),
                    cn.is_dir(),
                    dst_p,
                    cn.size,
                    cn.file_count,
                );
                if cn.is_dir() && cn.first_child != NO_NODE {
                    stack.push((new_id, child_id));
                }
            }
        }
    }

    /// Build a combined "Суммарно" tree from multiple scanned drive trees.
    pub fn build_combined(trees: &[&ScanTree]) -> ScanTree {
        let mut total_cap: u64 = 0;
        let mut total_free: u64 = 0;
        let mut has_cap = false;

        for t in trees {
            if let Some(c) = t.total_capacity {
                total_cap = total_cap.saturating_add(c);
                has_cap = true;
            }
            if let Some(f) = t.free_space {
                total_free = total_free.saturating_add(f);
            }
        }

        let mut combined = ScanTree::new(
            PathBuf::new(),
            "Суммарно".to_string(),
            if has_cap { Some(total_cap) } else { None },
            if has_cap { Some(total_free) } else { None },
            true,
        );

        let mut total_size: u64 = 0;
        let mut total_files: u64 = 0;

        for t in trees {
            let root_node = t.node(t.root);
            let drive_name = t.root_path.to_string_lossy().into_owned();
            let drive_id = combined.push_node(
                &drive_name,
                true,
                combined.root,
                root_node.size,
                root_node.file_count,
            );
            combined.copy_children_from(drive_id, t, t.root);
            total_size = total_size.saturating_add(root_node.size);
            total_files = total_files.saturating_add(root_node.file_count);
        }

        combined.nodes[combined.root as usize].size = total_size;
        combined.nodes[combined.root as usize].file_count = total_files;
        combined.sort_node_children(combined.root);
        combined
    }
}

pub struct ChildIter<'a> {
    tree: &'a ScanTree,
    cur: NodeId,
}

impl<'a> Iterator for ChildIter<'a> {
    type Item = NodeId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.cur != NO_NODE {
            let id = self.cur;
            self.cur = self.tree.nodes[id as usize].next_sibling;
            if !self.tree.nodes[id as usize].is_deleted() {
                return Some(id);
            }
        }
        None
    }
}

use crate::i18n::Lang;

/// Format byte sizes localized for EN ("49.9 GB", "1.12 TB") or RU ("49,9 ГБ", "1,12 ТБ").
pub fn format_bytes(bytes: u64, lang: Lang) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let (u_b, u_kb, u_mb, u_gb, u_tb) = match lang {
        Lang::En => ("B", "KB", "MB", "GB", "TB"),
        Lang::Ru => ("Б", "КБ", "МБ", "ГБ", "ТБ"),
    };

    let b = bytes as f64;
    let raw = if b >= TB {
        let v = b / TB;
        if v >= 10.0 {
            format!("{:.1} {}", v, u_tb)
        } else {
            format!("{:.2} {}", v, u_tb)
        }
    } else if b >= GB {
        let v = b / GB;
        if v >= 100.0 {
            format!("{:.0} {}", v, u_gb)
        } else {
            format!("{:.1} {}", v, u_gb)
        }
    } else if b >= MB {
        let v = b / MB;
        if v >= 100.0 {
            format!("{:.0} {}", v, u_mb)
        } else {
            format!("{:.1} {}", v, u_mb)
        }
    } else if b >= KB {
        let v = b / KB;
        format!("{:.1} {}", v, u_kb)
    } else {
        format!("{} {}", bytes, u_b)
    };

    match lang {
        Lang::En => raw,
        Lang::Ru => raw.replace('.', ","),
    }
}

/// Compact pair for drive cards: e.g. "312 / 476 GB" or "312 / 476 ГБ".
pub fn format_drive_pair(used: u64, total: u64, lang: Lang) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = GB * 1024.0;

    let (u_gb, u_tb) = match lang {
        Lang::En => ("GB", "TB"),
        Lang::Ru => ("ГБ", "ТБ"),
    };

    let raw = if (total as f64) >= TB * 1.5 {
        let u = used as f64 / TB;
        let t = total as f64 / TB;
        format!("{:.1} / {:.1} {}", u, t, u_tb)
    } else {
        let u = used as f64 / GB;
        let t = total as f64 / GB;
        if t >= 10.0 {
            format!("{:.0} / {:.0} {}", u, t, u_gb)
        } else {
            format!("{:.1} / {:.1} {}", u, t, u_gb)
        }
    };

    match lang {
        Lang::En => raw,
        Lang::Ru => raw.replace('.', ","),
    }
}

/// Format integer with locale-appropriate thousands separators: "115,241" (EN) or "115 241" (RU).
pub fn format_count(n: u64, lang: Lang) -> String {
    let sep = match lang {
        Lang::En => ',',
        Lang::Ru => ' ',
    };
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(b as char);
    }
    out
}

/// Localized pluralization for file counts ("1 file" / "115,241 files" or "1 файл" / "115 241 файл").
pub fn format_files(n: u64, lang: Lang) -> String {
    let word = match lang {
        Lang::En => {
            if n == 1 {
                "file"
            } else {
                "files"
            }
        }
        Lang::Ru => {
            let mod100 = n % 100;
            let mod10 = n % 10;
            if (11..=14).contains(&mod100) {
                "файлов"
            } else if mod10 == 1 {
                "файл"
            } else if (2..=4).contains(&mod10) {
                "файла"
            } else {
                "файлов"
            }
        }
    };
    format!("{} {}", format_count(n, lang), word)
}

pub fn format_percent(part: u64, total: u64, lang: Lang) -> String {
    if total == 0 {
        return "0%".to_string();
    }
    let pct = (part as f64 / total as f64) * 100.0;
    let raw = if pct >= 0.1 {
        format!("{:.1}%", pct)
    } else if pct > 0.0 {
        "<0.1%".to_string()
    } else {
        "0%".to_string()
    };
    match lang {
        Lang::En => raw,
        Lang::Ru => raw.replace('.', ","),
    }
}

pub fn format_duration(secs: f64, lang: Lang) -> String {
    let unit = match lang {
        Lang::En => "s",
        Lang::Ru => "с",
    };
    let raw = if secs < 10.0 {
        format!("{:.2} {}", secs, unit)
    } else {
        format!("{:.1} {}", secs, unit)
    };
    match lang {
        Lang::En => raw,
        Lang::Ru => raw.replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_formatting_ru_and_en() {
        assert_eq!(format_bytes(512, Lang::Ru), "512 Б");
        assert_eq!(format_bytes(512, Lang::En), "512 B");
        assert_eq!(format_bytes(1024 * 1024 * 50, Lang::Ru), "50,0 МБ");
        assert_eq!(format_bytes(1024 * 1024 * 50, Lang::En), "50.0 MB");
        assert_eq!(format_bytes(10_844_792_422, Lang::Ru), "10,1 ГБ");
        assert_eq!(format_bytes(10_844_792_422, Lang::En), "10.1 GB");
        assert_eq!(format_files(1, Lang::Ru), "1 файл");
        assert_eq!(format_files(1, Lang::En), "1 file");
        assert_eq!(format_files(2, Lang::Ru), "2 файла");
        assert_eq!(format_files(11, Lang::Ru), "11 файлов");
        assert_eq!(format_files(115_241, Lang::Ru), "115 241 файл");
        assert_eq!(format_files(115_241, Lang::En), "115,241 files");
        assert_eq!(format_files(412_890, Lang::Ru), "412 890 файлов");
    }

    #[test]
    fn test_tree_sort_remove_and_combined() {
        let mut t = ScanTree::new(
            PathBuf::from(r"C:\"),
            r"C:\".to_string(),
            Some(1000),
            Some(400),
            false,
        );
        let root = t.root;
        let small = t.push_node("small", true, root, 100, 2);
        let big = t.push_node("big", true, root, 500, 5);
        let _child = t.push_node("file.bin", false, big, 500, 5);
        t.nodes[root as usize].size = 600;
        t.nodes[root as usize].file_count = 7;
        t.sort_all_children();

        let children: Vec<NodeId> = t.children(root).collect();
        assert_eq!(children, vec![big, small]);
        assert_eq!(t.full_path(big).unwrap(), PathBuf::from(r"C:\big"));

        t.remove_node(big);
        assert_eq!(t.node(root).size, 100);
        assert_eq!(t.node(root).file_count, 2);
        assert_eq!(t.free_space, Some(900));

        let combined = ScanTree::build_combined(&[&t]);
        assert!(combined.is_combined);
        assert_eq!(combined.node(combined.root).size, 100);
    }
}

