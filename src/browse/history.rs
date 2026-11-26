//! Back/Forward navigation history.

use super::document::DocUri;

const LIMIT: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct NavEntry {
    pub uri: DocUri,
    /// Selection as byte offsets in the document snapshot.
    pub selection: std::ops::Range<usize>,
    pub scroll_y: f64,
}

#[derive(Default, Debug)]
pub struct History {
    back: Vec<NavEntry>,
    forward: Vec<NavEntry>,
}

impl History {
    /// Records `current` before a new navigation. Clears the forward stack.
    pub fn push(&mut self, current: NavEntry) {
        if self.back.last() != Some(&current) {
            self.back.push(current);
        }
        if self.back.len() > LIMIT {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    pub fn back(&mut self, current: Option<NavEntry>) -> Option<NavEntry> {
        let target = self.back.pop()?;
        if let Some(c) = current {
            self.forward.push(c);
        }
        Some(target)
    }

    pub fn forward(&mut self, current: Option<NavEntry>) -> Option<NavEntry> {
        let target = self.forward.pop()?;
        if let Some(c) = current {
            self.back.push(c);
        }
        Some(target)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, offset: usize) -> NavEntry {
        NavEntry {
            uri: DocUri::file(format!("/p/{name}")),
            selection: offset..offset,
            scroll_y: offset as f64 * 10.0,
        }
    }

    #[test]
    fn back_and_forward_restore_document_selection_and_scroll() {
        let mut h = History::default();
        h.push(at("A.java", 5));
        h.push(at("B.java", 7));
        let current = at("C.java", 9);
        assert_eq!(h.back(Some(current.clone())), Some(at("B.java", 7)));
        assert_eq!(h.back(Some(at("B.java", 7))), Some(at("A.java", 5)));
        assert_eq!(h.back(Some(at("A.java", 5))), None);
        assert!(h.can_go_forward());
        assert_eq!(h.forward(Some(at("A.java", 5))), Some(at("B.java", 7)));
        assert_eq!(h.forward(Some(at("B.java", 7))), Some(current));
        // A new navigation after going back discards the forward stack.
        h.back(Some(at("C.java", 9)));
        h.push(at("B.java", 7));
        assert!(!h.can_go_forward());
    }

    #[test]
    fn duplicates_are_collapsed() {
        let mut h = History::default();
        h.push(at("A.java", 1));
        h.push(at("A.java", 1));
        h.push(at("B.java", 2));
        assert_eq!(h.back(None), Some(at("B.java", 2)));
        assert_eq!(h.back(None), Some(at("A.java", 1)));
        assert!(!h.can_go_back());
    }
}
