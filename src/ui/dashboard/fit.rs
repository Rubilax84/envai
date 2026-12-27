//! A text cut or filled to so many cells of the screen. Some letters take two
//! of them, so letters are not counted.

/// The end of a text says more than its beginning: what is being typed, or
/// the folder at the end of a path.
pub(super) fn tail(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return text.into();
    }
    let mut room = width.saturating_sub(1);
    let fits = |(_, c): &(usize, char)| {
        let wide = cells(c.encode_utf8(&mut [0; 4]));
        let has_room = wide <= room;
        room = room.saturating_sub(wide);
        has_room
    };
    let kept = text.char_indices().rev().take_while(fits).last();
    let from = kept.map_or(text.len(), |(at, _)| at);
    let cut = if width == 0 { "" } else { "…" };
    format!("{cut}{}", &text[from..])
}

/// The beginning of a title says more than its end.
pub(super) fn head(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return text.into();
    }
    let mut room = width.saturating_sub(1);
    let fits = |c: &char| {
        let wide = cells(c.encode_utf8(&mut [0; 4]));
        let has_room = wide <= room;
        room = room.saturating_sub(wide);
        has_room
    };
    let kept: String = text.chars().take_while(fits).collect();
    let cut = if width == 0 { "" } else { "…" };
    format!("{kept}{cut}")
}

/// How many cells of the screen a text takes: some letters take two.
pub(super) fn cells(text: &str) -> usize {
    console::measure_text_width(text)
}

/// `text` with air after it up to so many cells.
pub(super) fn padded(text: &str, width: usize) -> String {
    let air = width.saturating_sub(cells(text));
    format!("{text}{}", " ".repeat(air))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_only_where_it_is_too_long() {
        for (width, start, end) in [
            (5, "abcde", "abcde"),
            (4, "abc…", "…cde"),
            (1, "…", "…"),
            (0, "", ""),
        ] {
            assert_eq!(head("abcde", width), start, "{width}");
            assert_eq!(tail("abcde", width), end, "{width}");
        }
    }

    #[test]
    fn a_wide_letter_takes_two_cells_and_is_never_halved() {
        assert_eq!(head("日本語", 6), "日本語");
        assert_eq!(head("日本語", 5), "日本…");
        assert_eq!(head("日本語", 4), "日…");
        assert_eq!(tail("日本語", 5), "…本語");
        assert_eq!(tail("日本語", 4), "…語");
        assert_eq!(padded("日本", 6), "日本  ");
        assert_eq!(padded("日本", 3), "日本");
    }
}
