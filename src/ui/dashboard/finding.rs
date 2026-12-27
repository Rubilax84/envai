//! What is typed to find a conversation, and which of them have it.

use ratatui::crossterm::event::KeyCode;

use super::press::edit;

/// The key that begins it.
pub(super) const KEY: char = '/';

/// The words typed so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Finding {
    text: String,
}

impl Finding {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn type_in(&mut self, key: KeyCode) {
        edit(&mut self.text, key);
    }

    /// Every word stands in one of `texts`, in letters of either size.
    pub(super) fn is_in(&self, texts: &[&str]) -> bool {
        let texts: Vec<_> = texts.iter().map(|text| text.to_lowercase()).collect();
        let wanted = self.text.to_lowercase();
        let mut words = wanted.split_whitespace();
        words.all(|word| texts.iter().any(|text| text.contains(word)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(typed: &str, texts: &[&str]) -> bool {
        let mut finding = Finding::default();
        typed
            .chars()
            .for_each(|c| finding.type_in(KeyCode::Char(c)));
        finding.is_in(texts)
    }

    #[test]
    fn every_word_is_looked_for_in_any_of_the_texts_and_in_any_order() {
        let texts = ["Дашборд и страницы", "~/work/envai"];
        for typed in ["", "  ", "дашборд", "СТРАНИЦЫ даш", "envai даш", "ENV"]
        {
            assert!(finds(typed, &texts), "{typed}");
        }
        for typed in ["dash", "envai лендинг", "страницы~"] {
            assert!(!finds(typed, &texts), "{typed}");
        }
    }
}
