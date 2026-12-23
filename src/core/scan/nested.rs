//! How much is read of the commands a command holds inside one another
//! (`sh -c '...'`, `$(...)`). `sh -c "$(...)"` holds what is inside it in two
//! ways, so by depth alone the work would double with each level: it is
//! bounded by the length of the command too.

/// How deep commands are read: honest scripts have been met with 5 levels.
const DEEP: usize = 8;
/// How many times its own length is read of a command: what honest scripts
/// hold deep inside is short.
const TIMES: usize = 3;
/// What is read besides, whatever its length, in bytes.
const SHORT: usize = 10_000;

#[derive(Debug)]
pub struct Nested {
    /// How many bytes may be read yet.
    left: usize,
    cut: bool,
}

impl Nested {
    pub fn of(command: &str) -> Self {
        Self {
            left: command.len() * TIMES + SHORT,
            cut: false,
        }
    }

    /// Whether the `inner` command, `depth` levels inside, is to be read.
    pub fn reads(&mut self, inner: &str, depth: usize) -> bool {
        let reads = depth <= DEEP && inner.len() <= self.left;
        match reads {
            true => self.left -= inner.len(),
            false => self.cut = true,
        }
        reads
    }

    /// Whether some of it was not read.
    pub fn is_cut(&self) -> bool {
        self.cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_as_deep_as_honest_scripts_go() {
        let mut nested = Nested::of("a");
        assert!(nested.reads("a", 0) && nested.reads("a", DEEP));
        assert!(!nested.is_cut());
        assert!(!nested.reads("a", DEEP + 1));
        assert!(nested.is_cut());
        assert!(nested.reads("a", 1), "the rest is read all the same");
        assert!(nested.is_cut());
    }

    #[test]
    fn it_is_read_for_no_more_than_so_many_times_its_length() {
        let command = "a".repeat(SHORT);
        let mut nested = Nested::of(&command);
        for _ in 0..=TIMES {
            assert!(nested.reads(&command, 1));
        }
        assert!(!nested.is_cut());
        assert!(!nested.reads("a", 1));
        assert!(nested.is_cut());
    }
}
