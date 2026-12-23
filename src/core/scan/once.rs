//! Values in the order they were met, each once: a file of hostile text may
//! name as many as it has lines, so none is looked for among all the rest.

use std::collections::HashSet;
use std::hash::Hash;

#[derive(Debug)]
pub struct Once<T> {
    met: HashSet<T>,
    all: Vec<T>,
}

impl<T> Default for Once<T> {
    fn default() -> Self {
        Self {
            met: HashSet::new(),
            all: Vec::new(),
        }
    }
}

impl<T: Clone + Eq + Hash> Once<T> {
    pub fn push(&mut self, value: T) {
        if !self.met.contains(&value) {
            self.met.insert(value.clone());
            self.all.push(value);
        }
    }

    pub fn into_all(self) -> Vec<T> {
        self.all
    }
}

impl<T: Clone + Eq + Hash> Extend<T> for Once<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        values.into_iter().for_each(|value| self.push(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_value_is_kept_once_where_it_was_first_met() {
        let mut once = Once::default();
        once.push("b");
        once.extend(["a", "b", "c", "a"]);
        assert_eq!(once.into_all(), ["b", "a", "c"]);
    }
}
