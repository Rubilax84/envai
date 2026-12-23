//! A drawn screen written down cell for cell: the styles used and a letter
//! for each, then every row as its text and, under it, the styles its cells
//! have, `a30 b5` being thirty cells of `a` and five of `b`.

use envai::core::release::Version;
use ratatui::buffer::{Buffer, Cell};
use ratatui::style::{Color, Modifier};

/// What comes before the version in a header that begins with it.
const BEFORE_VERSION: &str = " envai ";
/// Stands for the version of the envai that draws, so a release changes no
/// picture. No version is shorter.
const ANY_VERSION: &str = "0.0.0";
/// The least room between the two halves of the header: a longer version
/// takes from it, and with none left the folder would be cut.
const HEADER_ROOM: usize = 2;
/// The rows a header with a logo in it has at the most.
const TALL_HEADER: usize = 6;
/// More than the alphabet has: a logo may go from one colour to another.
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\
    αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ";

type Look = (Color, Color, Modifier);

pub fn of(buffer: &Buffer) -> String {
    let width = usize::from(buffer.area.width);
    let mut rows: Vec<Vec<Cell>> = buffer.content.chunks(width).map(<[_]>::to_vec).collect();
    let version = Version::of_envai().to_string();
    for row in rows.iter_mut().take(TALL_HEADER) {
        if says_version(row, &version) {
            *row = with_any_version(row, &version);
        }
        steady_at_right(row, &version);
    }

    let mut looks: Vec<Look> = Vec::new();
    let mut drawn = String::new();
    for row in &rows {
        let text: String = row.iter().map(symbol).collect();
        let runs: Vec<String> = row
            .chunk_by(|a, b| look(a) == look(b))
            .map(|run| format!("{}{}", letter(&mut looks, look(&run[0])), run.len()))
            .collect();
        drawn += &format!("|{}\n  {}\n", text.trim_end_matches(' '), runs.join(" "));
    }
    let legend = looks.iter().zip(LETTERS.chars());
    let legend: String = legend
        .map(|(look, letter)| format!("{letter} {}\n", said(look)))
        .collect();
    format!("{legend}{drawn}")
}

/// Whether `row` begins with envai's name and its version.
fn says_version(row: &[Cell], version: &str) -> bool {
    let text: String = row.iter().map(symbol).collect();
    text.starts_with(&format!("{BEFORE_VERSION}{version}"))
}

/// The header as it would be with `ANY_VERSION` in it: what the other
/// version took, the blank between the two halves gets back.
fn with_any_version(row: &[Cell], version: &str) -> Vec<Cell> {
    let at = BEFORE_VERSION.len();
    let text: String = row.iter().map(symbol).collect();
    let end = at + version.len();
    let mut steady = row[..at].to_vec();
    steady.extend(ANY_VERSION.chars().map(|c| {
        let mut cell = row[at].clone();
        cell.set_char(c);
        cell
    }));
    let rest: Vec<&[Cell]> = row[end..]
        .chunk_by(|a, b| (a.symbol() == " ") == (b.symbol() == " "))
        .collect();
    let blanks = rest
        .iter()
        .enumerate()
        .filter(|(_, run)| run[0].symbol() == " ");
    let (widest, blank) = blanks.max_by_key(|(_, run)| run.len()).expect("no blank");
    assert!(
        blank.len() >= HEADER_ROOM,
        "the header is too full for a longer version: {text}"
    );
    for (n, run) in rest.iter().enumerate() {
        steady.extend_from_slice(run);
        if n == widest {
            let given_back = version.len() - ANY_VERSION.len();
            steady.extend(std::iter::repeat_n(run[0].clone(), given_back));
        }
    }
    steady
}

/// The same for a header whose version ends its row: there the blank before
/// envai's name gets back what the version took.
fn steady_at_right(row: &mut [Cell], version: &str) {
    let text: String = row.iter().map(symbol).collect();
    let name = BEFORE_VERSION.trim_start();
    let said = format!("{name}{version}");
    let Some(before) = text.trim_end().strip_suffix(&said) else {
        return;
    };
    let from = before.chars().count();
    let end = from + said.chars().count();
    let steady = format!("{name}{ANY_VERSION}");
    let version = row[from].clone();
    if let Some(blank) = from.checked_sub(1).map(|n| row[n].clone()) {
        row[from..end].fill(blank);
    }
    for (cell, c) in row[..end].iter_mut().rev().zip(steady.chars().rev()) {
        *cell = version.clone();
        cell.set_char(c);
    }
}

/// One character a cell, so that a row's text can be read back into cells.
fn symbol(cell: &Cell) -> char {
    let mut chars = cell.symbol().chars();
    match (chars.next(), chars.next()) {
        (Some(only), None) => only,
        _ => panic!("a cell of {:?}", cell.symbol()),
    }
}

fn look(cell: &Cell) -> Look {
    (cell.fg, cell.bg, cell.modifier)
}

fn letter(looks: &mut Vec<Look>, look: Look) -> char {
    let at = looks.iter().position(|known| *known == look);
    let at = at.unwrap_or_else(|| {
        looks.push(look);
        looks.len() - 1
    });
    LETTERS.chars().nth(at).expect("more looks than letters")
}

fn said((fg, bg, modifier): &Look) -> String {
    match modifier.is_empty() {
        true => format!("{fg} on {bg}"),
        false => format!("{fg} on {bg} {modifier:?}"),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    use super::*;

    fn header(version: &str, gap: usize) -> Vec<Cell> {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 60, 1));
        let left = format!("{BEFORE_VERSION}{version}");
        let red = Style::new().fg(Color::Red);
        buffer.set_string(0, 0, &left, red);
        buffer.set_string((left.len() + gap) as u16, 0, "~/shop uses work", red);
        buffer.content[..left.len() + gap + 17].to_vec()
    }

    #[test]
    fn a_header_is_the_same_whatever_the_version() {
        let steady = with_any_version(&header("0.0.0", 20), "0.0.0");
        assert_eq!(steady, header("0.0.0", 20));
        for (version, gap) in [("0.43.0", 19), ("0.100.0", 18), ("1.0.0-rc1", 16)] {
            assert_eq!(with_any_version(&header(version, gap), version), steady);
        }
    }

    #[test]
    fn a_header_that_names_no_envai_has_no_version_to_look_for() {
        assert!(says_version(&header("0.43.0", 19), "0.43.0"));
        assert!(!says_version(&header("0.43.0", 19), "0.44.0"));
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 2));
        buffer.set_string(0, 1, "███ ~/shop", Style::new());
        assert!(!says_version(&buffer.content[40..], ""));
        assert!(of(&buffer).contains("|███ ~/shop"));
    }

    #[test]
    fn a_header_is_found_in_each_row_it_may_stand_in() {
        let version = Version::of_envai();
        for y in 0..TALL_HEADER as u16 {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 8));
            let said = format!("{BEFORE_VERSION}{version}");
            buffer.set_string(0, y, said, Style::new());
            let steady = format!("|{BEFORE_VERSION}{ANY_VERSION}\n");
            assert!(of(&buffer).contains(&steady), "row {y}");
        }
    }

    #[test]
    fn a_version_that_ends_its_row_is_steady_too() {
        let row = |version: &str| {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 1));
            let red = Style::new().fg(Color::Red);
            let said = format!("envai {version}");
            buffer.set_string(38 - said.len() as u16, 0, said, red);
            buffer.set_string(0, 0, "~/shop", Style::new());
            buffer.content
        };
        for version in ["0.0.0", "0.43.0", "0.100.0", "1.0.0-rc1"] {
            let mut steady = row(version);
            steady_at_right(&mut steady, version);
            assert_eq!(steady, row("0.0.0"), "{version}");
        }
        let mut other = row("0.43.0");
        steady_at_right(&mut other, "0.44.0");
        assert_eq!(other, row("0.43.0"));
    }

    #[test]
    #[should_panic(expected = "too full")]
    fn a_header_with_no_room_for_a_longer_version_is_no_picture() {
        with_any_version(&header("0.43.0", 1), "0.43.0");
    }

    #[test]
    fn a_picture_tells_the_text_the_colours_and_the_weight() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 3));
        let version = Version::of_envai();
        buffer.set_string(0, 1, format!("{BEFORE_VERSION}{version}"), Style::new());
        let plain = of(&buffer);
        let changes: [&dyn Fn(&mut Cell); 4] = [
            &|cell| _ = cell.set_char('x'),
            &|cell| _ = cell.set_fg(Color::Indexed(75)),
            &|cell| _ = cell.set_bg(Color::Rgb(1, 2, 3)),
            &|cell| cell.modifier = Modifier::BOLD,
        ];
        for change in changes {
            let mut changed = buffer.clone();
            change(&mut changed[(39, 2)]);
            assert_ne!(of(&changed), plain);
        }
    }
}
