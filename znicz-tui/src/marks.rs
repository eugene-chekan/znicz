//! Marked rows in a list: what `a`, `L` and `d` act on when there are any.

/// Marked keys, in the order they were marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marks<K> {
    keys: Vec<K>,
}

impl<K> Default for Marks<K> {
    fn default() -> Self {
        Self { keys: Vec::new() }
    }
}

impl<K: Clone + PartialEq> Marks<K> {
    /// Mark `key` if it is not marked, unmark it if it is.
    pub fn toggle(&mut self, key: K) {
        match self.keys.iter().position(|marked| *marked == key) {
            Some(index) => {
                self.keys.remove(index);
            }
            None => self.keys.push(key),
        }
    }

    /// Mark every key. Keys already marked keep their place.
    pub fn mark_all(&mut self, keys: impl IntoIterator<Item = K>) {
        for key in keys {
            if !self.is_marked(&key) {
                self.keys.push(key);
            }
        }
    }

    pub fn clear(&mut self) {
        self.keys.clear();
    }

    pub fn is_marked(&self, key: &K) -> bool {
        self.keys.contains(key)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// In the order they were marked.
    pub fn in_marked_order(&self) -> &[K] {
        &self.keys
    }

    /// The marked keys among `list`, in list order.
    pub fn in_list_order(&self, list: &[K]) -> Vec<K> {
        list.iter()
            .filter(|key| self.is_marked(key))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_marks_and_unmarks() {
        let mut marks = Marks::default();
        marks.toggle(3);
        assert!(marks.is_marked(&3));
        marks.toggle(3);
        assert!(marks.is_empty());
    }

    #[test]
    fn mark_all_keeps_existing_marks_once() {
        let mut marks = Marks::default();
        marks.toggle(2);
        marks.mark_all([1, 2, 3]);
        assert_eq!(marks.in_marked_order(), &[2, 1, 3]);
        assert_eq!(marks.len(), 3);
    }

    #[test]
    fn list_order_follows_the_list() {
        let mut marks = Marks::default();
        marks.mark_all(["c", "a"]);
        assert_eq!(marks.in_list_order(&["a", "b", "c"]), vec!["a", "c"]);
    }

    #[test]
    fn clear_drops_everything() {
        let mut marks = Marks::default();
        marks.mark_all([1, 2]);
        marks.clear();
        assert_eq!(marks.len(), 0);
    }
}
