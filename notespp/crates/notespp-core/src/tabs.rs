use std::path::{Path, PathBuf};

use crate::encoding::TextEncoding;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

#[derive(Debug, Clone)]
pub struct TabState {
    pub id: TabId,
    pub path: Option<PathBuf>,
    pub untitled_number: Option<usize>,
    pub backup_path: Option<PathBuf>,
    pub lang: String,
    pub encoding: TextEncoding,
    pub modified: bool,
    pub is_empty_initial: bool,
    pub doc_ptr: isize,
    pub anchor: isize,
    pub current_pos: isize,
    pub first_visible_line: isize,
}

impl TabState {
    pub fn display_name(&self) -> String {
        if let Some(path) = &self.path {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                return name.to_string();
            }
            return path.display().to_string();
        }
        format!("new {}", self.untitled_number.unwrap_or(1))
    }

    pub fn is_reusable_untitled(&self) -> bool {
        self.path.is_none() && !self.modified && self.is_empty_initial
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    FocusExisting(TabId),
    ReuseActive(TabId),
    CreateNew(TabId),
}

#[derive(Debug, Default)]
pub struct TabManager {
    tabs: Vec<TabState>,
    active_index: usize,
    next_id: u64,
    next_untitled: usize,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active_index: 0,
            next_id: 1,
            next_untitled: 1,
        }
    }

    pub fn tabs(&self) -> &[TabState] {
        &self.tabs
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        self.tabs.get(self.active_index)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabState> {
        self.tabs.get_mut(self.active_index)
    }

    pub fn find_by_id(&self, id: TabId) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn find_by_id_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn add_untitled(&mut self, lang: &str, doc_ptr: isize) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let num = self.next_untitled;
        self.next_untitled += 1;

        self.tabs.push(TabState {
            id,
            path: None,
            untitled_number: Some(num),
            backup_path: None,
            lang: lang.to_string(),
            encoding: TextEncoding::Utf8,
            modified: false,
            is_empty_initial: true,
            doc_ptr,
            anchor: 0,
            current_pos: 0,
            first_visible_line: 0,
        });
        self.active_index = self.tabs.len() - 1;
        id
    }

    pub fn add_restored_untitled(
        &mut self,
        untitled_num: usize,
        lang: &str,
        encoding: TextEncoding,
        doc_ptr: isize,
        backup_path: Option<PathBuf>,
        modified: bool,
        anchor: isize,
        current_pos: isize,
        first_visible_line: isize,
    ) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.next_untitled = self.next_untitled.max(untitled_num + 1);
        self.tabs.push(TabState {
            id,
            path: None,
            untitled_number: Some(untitled_num),
            backup_path,
            lang: lang.to_string(),
            encoding,
            modified,
            is_empty_initial: !modified,
            doc_ptr,
            anchor,
            current_pos,
            first_visible_line,
        });
        self.active_index = self.tabs.len() - 1;
        id
    }

    pub fn add_file(&mut self, path: PathBuf, lang: &str, doc_ptr: isize) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(TabState {
            id,
            path: Some(path),
            untitled_number: None,
            backup_path: None,
            lang: lang.to_string(),
            encoding: TextEncoding::Utf8,
            modified: false,
            is_empty_initial: false,
            doc_ptr,
            anchor: 0,
            current_pos: 0,
            first_visible_line: 0,
        });
        self.active_index = self.tabs.len() - 1;
        id
    }

    pub fn add_restored_file(
        &mut self,
        path: PathBuf,
        lang: &str,
        encoding: TextEncoding,
        doc_ptr: isize,
        backup_path: Option<PathBuf>,
        modified: bool,
        anchor: isize,
        current_pos: isize,
        first_visible_line: isize,
    ) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.push(TabState {
            id,
            path: Some(path),
            untitled_number: None,
            backup_path,
            lang: lang.to_string(),
            encoding,
            modified,
            is_empty_initial: false,
            doc_ptr,
            anchor,
            current_pos,
            first_visible_line,
        });
        self.active_index = self.tabs.len() - 1;
        id
    }

    pub fn plan_open(&mut self, path: &Path, lang: &str, new_doc_ptr: impl FnOnce() -> isize) -> OpenTarget {
        if let Some(existing_idx) = self.tabs.iter().position(|t| t.path.as_deref() == Some(path)) {
            self.active_index = existing_idx;
            return OpenTarget::FocusExisting(self.tabs[existing_idx].id);
        }

        if let Some(active) = self.tabs.get_mut(self.active_index) {
            if active.is_reusable_untitled() {
                active.path = Some(path.to_path_buf());
                active.untitled_number = None;
                active.lang = lang.to_string();
                active.modified = false;
                active.is_empty_initial = false;
                active.anchor = 0;
                active.current_pos = 0;
                active.first_visible_line = 0;
                return OpenTarget::ReuseActive(active.id);
            }
        }

        let id = self.add_file(path.to_path_buf(), lang, new_doc_ptr());
        OpenTarget::CreateNew(id)
    }

    pub fn select(&mut self, id: TabId) -> bool {
        if let Some(idx) = self.index_of(id) {
            self.active_index = idx;
            true
        } else {
            false
        }
    }

    pub fn select_next(&mut self) -> Option<TabId> {
        if self.tabs.is_empty() {
            return None;
        }
        self.active_index = (self.active_index + 1) % self.tabs.len();
        self.active_tab().map(|t| t.id)
    }

    pub fn select_prev(&mut self) -> Option<TabId> {
        if self.tabs.is_empty() {
            return None;
        }
        self.active_index = if self.active_index == 0 {
            self.tabs.len() - 1
        } else {
            self.active_index - 1
        };
        self.active_tab().map(|t| t.id)
    }

    pub fn remove_tab(&mut self, id: TabId) -> Option<TabState> {
        let idx = self.index_of(id)?;
        let removed = self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_index = 0;
        } else if self.active_index >= self.tabs.len() {
            self.active_index = self.tabs.len() - 1;
        } else if idx < self.active_index {
            self.active_index -= 1;
        }
        Some(removed)
    }

    pub fn dirty_tab_ids(&self) -> Vec<TabId> {
        self.tabs
            .iter()
            .filter(|t| t.modified)
            .map(|t| t.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untitled_naming_and_reuse() {
        let mut mgr = TabManager::new();
        let t1 = mgr.add_untitled("normal", 100);
        assert_eq!(mgr.active_tab().unwrap().display_name(), "new 1");

        let p = PathBuf::from("/tmp/hello.rs");
        let outcome = mgr.plan_open(&p, "rust", || 200);
        assert_eq!(outcome, OpenTarget::ReuseActive(t1));
        assert_eq!(mgr.tabs().len(), 1);
        assert_eq!(mgr.active_tab().unwrap().display_name(), "hello.rs");

        // Opening same path again focuses existing tab
        let outcome2 = mgr.plan_open(&p, "rust", || 300);
        assert_eq!(outcome2, OpenTarget::FocusExisting(t1));
        assert_eq!(mgr.tabs().len(), 1);

        // Opening another file creates a second tab
        let p2 = PathBuf::from("/tmp/two.py");
        let outcome3 = mgr.plan_open(&p2, "python", || 400);
        assert!(matches!(outcome3, OpenTarget::CreateNew(_)));
        assert_eq!(mgr.tabs().len(), 2);
        assert_eq!(mgr.active_tab().unwrap().display_name(), "two.py");
    }

    #[test]
    fn cycling_and_removal_keeps_valid_active_index() {
        let mut mgr = TabManager::new();
        let a = mgr.add_untitled("normal", 1);
        let b = mgr.add_untitled("normal", 2);
        let c = mgr.add_untitled("normal", 3);
        assert_eq!(mgr.active_tab().unwrap().id, c);

        assert_eq!(mgr.select_next(), Some(a));
        assert_eq!(mgr.select_prev(), Some(c));

        mgr.find_by_id_mut(b).unwrap().modified = true;
        assert_eq!(mgr.dirty_tab_ids(), vec![b]);

        mgr.remove_tab(a);
        assert_eq!(mgr.active_tab().unwrap().id, c);
        mgr.remove_tab(c);
        assert_eq!(mgr.active_tab().unwrap().id, b);
    }
}
