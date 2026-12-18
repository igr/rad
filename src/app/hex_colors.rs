//! Hex colors in the text of Browse and Review, such as `#FFAE34`, `0xFFAE34` and `0xFFFFAE34`:
//! each one is drawn on its own color.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use gpui_kit::component::diff::{DiffFile, DiffLinePosition, DiffSide, DiffSpanHighlight};
use gpui_kit::component::input::{
    EditorState, RangeDecoration, RangeDecorationCollection, RangeDecorationStyle, TextDecoration,
    TextDecorationCollection,
};
use gpui_kit::*;
use regex::Regex;

/// A color farther right in its line stays plain: the editor needs longer for each color the
/// farther right it is, so a file that is one long line would scroll slowly.
const LINE_LIMIT: usize = 1_000;

/// The colors of a text or a diff after this many stay plain.
const COLOR_LIMIT: usize = 10_000;

static HEX_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)(?:#|\b0[xX])(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6})\b").expect("a valid pattern")
});

/// A hex color in a text.
struct HexColor {
    range: Range<usize>,
    /// `0xRRGGBB`, without the transparency: a number with a transparent color stays readable.
    rgb: u32,
}

impl HexColor {
    fn fill(&self) -> Hsla {
        rgb(self.rgb).into()
    }

    /// The color of the number itself: white on a dark color, black on a light one.
    fn text(&self) -> Hsla {
        let [_, r, g, b] = self.rgb.to_be_bytes().map(u32::from);
        if 299 * r + 587 * g + 114 * b < 128_000 {
            white()
        } else {
            black()
        }
    }
}

/// The hex colors in `text`: `#` or `0x` with 6 digits, or with 8 digits. The transparency is in
/// the first two of the 8 digits after `0x`, and in the last two after `#`, as in CSS.
fn hex_colors(text: &str) -> impl Iterator<Item = HexColor> + '_ {
    let near_line_start =
        |at: usize| at < LINE_LIMIT || text.as_bytes()[at - LINE_LIMIT..at].contains(&b'\n');
    HEX_COLOR
        .find_iter(text)
        .filter(move |m| near_line_start(m.start()))
        .map(|m| {
            let digits = match m.as_str().strip_prefix('#') {
                Some(digits) => &digits[..6],
                None => &m.as_str()[m.len() - 6..],
            };
            HexColor {
                range: m.range(),
                rgb: u32::from_str_radix(digits, 16).expect("six hex digits"),
            }
        })
}

/// The colored numbers in an editor of Browse. Its selection and the matches of Find in File show
/// on top of the colors.
pub struct EditorColors {
    fills: RangeDecorationCollection,
    texts: TextDecorationCollection,
}

impl EditorColors {
    pub fn new(editor: &mut EditorState, cx: &mut Context<EditorState>) -> Self {
        Self {
            fills: editor.create_range_decorations_collection(Vec::new(), cx),
            texts: editor.create_decorations_collection(Vec::new(), cx),
        }
    }

    /// Colors the hex colors of `text`, the editor's text, or none while View → Show Hex Colors is
    /// off.
    pub fn show(&self, text: &str, cx: &mut App) {
        let limit = if crate::config::show_hex_colors(cx) {
            COLOR_LIMIT
        } else {
            0
        };
        let (fills, texts) = hex_colors(text)
            .take(limit)
            .map(|color| {
                let fill = RangeDecoration::new(color.range.clone())
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(color.fill());
                (
                    fill,
                    TextDecoration::new(color.range.clone(), color.text().into()),
                )
            })
            .unzip();
        self.fills.set(fills, cx);
        self.texts.set(texts, cx);
    }
}

/// A colored number in a diff.
pub struct DiffColor {
    number: String,
    highlight: DiffSpanHighlight,
}

/// What the diff draws for `colors` while the text `selected` is selected in it. The kit draws a
/// selection in place of a color but keeps the number's white or black text, which is then hard to
/// read, so a number in the selection is plain. The kit does not say where the selection is: an
/// equal number in another place is plain too.
pub fn diff_highlights(colors: &[DiffColor], selected: &str) -> Vec<DiffSpanHighlight> {
    let whole: HashSet<&str> = HEX_COLOR.find_iter(selected).map(|m| m.as_str()).collect();
    let word_end = selected.find(|c: char| !c.is_ascii_alphanumeric());
    let first_word = &selected[..word_end.unwrap_or(selected.len())];
    // The selection starts in the number, is a part of it, or ends in it. One character is too
    // little to tell.
    let in_part = |number: &str| {
        (first_word.len() > 1 && number.ends_with(first_word))
            || (selected.len() > 1 && number.contains(selected))
            || (2..number.len()).any(|n| selected.ends_with(&number[..n]))
    };
    colors
        .iter()
        .filter(|c| !whole.contains(c.number.as_str()) && !in_part(&c.number))
        .map(|c| c.highlight.clone())
        .collect()
}

/// The colored numbers in the diff of `files`, which `patch` describes.
pub fn diff_colors(patch: &str, files: &[DiffFile]) -> Vec<DiffColor> {
    let mut files = files.iter();
    let mut path = SharedString::default();
    // The lines that the hunk still has, old and new.
    let (mut old, mut new) = (0..0, 0..0);
    let mut colors = Vec::new();
    for line in patch.split('\n') {
        if old.is_empty() && new.is_empty() {
            if line.starts_with("diff --git ") {
                path = files.next().map(|f| f.path().clone()).unwrap_or_default();
            } else if let Some(hunk) = hunk_lines(line) {
                (old, new) = hunk;
            }
            continue;
        }
        let (in_old, in_new) = match line.as_bytes().first() {
            Some(b'\\') => continue,
            Some(b'-') => (old.next(), None),
            Some(b'+') => (None, new.next()),
            _ => (old.next(), new.next()),
        };
        let text = line.get(1..).unwrap_or_default();
        for color in hex_colors(text) {
            for (side, number) in [(DiffSide::Original, in_old), (DiffSide::Modified, in_new)] {
                let Some(number) = number else { continue };
                if colors.len() == COLOR_LIMIT {
                    return colors;
                }
                let position = DiffLinePosition::new(path.clone(), side, number);
                colors.push(DiffColor {
                    number: text[color.range.clone()].to_string(),
                    highlight: DiffSpanHighlight::new(position, color.range.clone())
                        .with_background(color.fill())
                        .with_foreground(color.text()),
                });
            }
        }
    }
    colors
}

/// The old and the new line numbers of the hunk that starts with `header`, such as
/// `@@ -3,2 +3,4 @@`.
fn hunk_lines(header: &str) -> Option<(Range<usize>, Range<usize>)> {
    let (ranges, _) = header.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let lines = |part: &str| {
        let (start, count) = part.split_once(',').unwrap_or((part, "1"));
        let start: usize = start.parse().ok()?;
        Some(start..start + count.parse::<usize>().ok()?)
    };
    Some((lines(old)?, lines(new)?))
}

#[cfg(test)]
mod tests {
    use super::{LINE_LIMIT, diff_colors, diff_highlights, hex_colors};
    use gpui_kit::component::diff::{DiffFile, DiffSide};
    use gpui_kit::{black, white};
    use std::ops::Range;

    fn found(text: &str) -> Vec<(&str, u32)> {
        hex_colors(text).map(|c| (&text[c.range], c.rgb)).collect()
    }

    #[test]
    fn a_hash_or_0x_with_six_digits_is_a_color() {
        assert_eq!(
            found("ž {color:#FFAE34} rgb(0xFFAE34)\n0xffae34, 0X00ff7F"),
            [
                ("#FFAE34", 0xFFAE34),
                ("0xFFAE34", 0xFFAE34),
                ("0xffae34", 0xFFAE34),
                ("0X00ff7F", 0x00FF7F),
            ]
        );
    }

    #[test]
    fn eight_digits_have_the_transparency_first_after_0x_and_last_after_a_hash() {
        assert_eq!(
            found("0xFFFFAe34 0x00FFAE34 #FFAE3480"),
            [
                ("0xFFFFAe34", 0xFFAE34),
                ("0x00FFAE34", 0xFFAE34),
                ("#FFAE3480", 0xFFAE34),
            ]
        );
    }

    #[test]
    fn other_numbers_and_words_are_not_colors() {
        for text in [
            "FFAE34",
            "#FFF",
            "#FFAE3",
            "#FFAE345",
            "#FFAE34567",
            "#facades",
            "#GGAE34",
            "0xFF",
            "0xFFAE3",
            "0xFFAE345",
            "0xFFAE34567",
            "0xFFAE34_00",
            "10xFFAE34",
            "_0xFFAE34",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn a_color_far_to_the_right_in_a_line_stays_plain() {
        let pad = " ".repeat(LINE_LIMIT);
        assert_eq!(found(&format!("{pad}#FFAE34")), []);
        assert_eq!(found(&format!("{}#FFAE34", &pad[1..])).len(), 1);
        let second_line = format!("{pad}\n{}#FFAE34 #000000", &pad[1..]);
        assert_eq!(found(&second_line), [("#FFAE34", 0xFFAE34)]);
    }

    #[test]
    fn the_text_is_white_on_dark_colors_and_black_on_light_ones() {
        let text_on = |color: &str| hex_colors(color).next().unwrap().text();
        for color in ["#000000", "#0000FF", "#FF0000", "#7A3E9D", "#606060"] {
            assert_eq!(text_on(color), white(), "{color}");
        }
        for color in ["#FFFFFF", "#FFAE34", "#FFFF00", "#00FF00", "#A0A0A0"] {
            assert_eq!(text_on(color), black(), "{color}");
        }
    }

    fn in_diff(patch: &str) -> Vec<(String, bool, usize, Range<usize>)> {
        diff_highlights(&diff_colors(patch, &DiffFile::parse(patch).unwrap()), "")
            .iter()
            .map(|h| {
                let line = h.position();
                assert!(h.background().is_some() && h.foreground().is_some());
                let new = line.side() == DiffSide::Modified;
                (line.path().to_string(), new, line.line(), h.span())
            })
            .collect()
    }

    #[test]
    fn a_diff_has_the_colors_of_its_lines_on_their_sides() {
        let patch = "diff --git a/a.css b/a.css\n\
                     --- a/a.css\n\
                     +++ b/a.css\n\
                     @@ -3,3 +3,4 @@ p { color: #112233\n \
                     a #FFAE34\n\
                     -b #FFAE34\n\
                     +b: #FFAE34\n\
                     +\n \
                     c\n\
                     @@ -20 +21 @@\n\
                     --- #FFAE34\n\
                     \\ No newline at end of file\n\
                     +++ 0xFFAE34 #FFAE34\n\
                     \\ No newline at end of file\n";
        let path = || "a.css".to_string();
        assert_eq!(
            in_diff(patch),
            [
                (path(), false, 3, 2..9),
                (path(), true, 3, 2..9),
                (path(), false, 4, 2..9),
                (path(), true, 4, 3..10),
                (path(), false, 20, 3..10),
                (path(), true, 21, 3..11),
                (path(), true, 21, 12..19),
            ]
        );
    }

    #[test]
    fn each_file_of_a_diff_has_its_own_colors() {
        let patch = "diff --git a/old b/old\n\
                     deleted file mode 100644\n\
                     --- a/old\n\
                     +++ /dev/null\n\
                     @@ -1 +0,0 @@\n\
                     -#FFAE34\n\
                     diff --git a/#112233 b/#112233\n\
                     new file mode 100644\n\
                     --- /dev/null\n\
                     +++ b/#112233\n\
                     @@ -0,0 +1,2 @@\n\
                     +\n\
                     +#FFAE34\n";
        assert_eq!(
            in_diff(patch),
            [
                ("old".to_string(), false, 1, 0..7),
                ("#112233".to_string(), true, 2, 0..7),
            ]
        );
    }

    #[test]
    fn a_number_in_the_selected_text_of_a_diff_is_plain() {
        let patch = "diff --git a/a b/a\n\
                     new file mode 100644\n\
                     --- /dev/null\n\
                     +++ b/a\n\
                     @@ -0,0 +1,3 @@\n\
                     +a: #0000FF;\n\
                     +b: 0xFFAE34;\n\
                     +c: #FF0000;\n";
        let colors = diff_colors(patch, &DiffFile::parse(patch).unwrap());
        let colored_lines = |selected: &str| -> Vec<usize> {
            let shown = diff_highlights(&colors, selected);
            shown.iter().map(|h| h.position().line()).collect()
        };
        for no_number in ["", "a", "F", "b: ", ";\nb: "] {
            assert_eq!(colored_lines(no_number), [1, 2, 3], "{no_number:?}");
        }
        assert_eq!(colored_lines("a: #0000FF;"), [2, 3]);
        assert_eq!(colored_lines("a: #0000FF;\nb: 0xFFAE34"), [3]);
        // A double click selects the digits without the hash.
        assert_eq!(colored_lines("0000FF"), [2, 3]);
        // The selection starts in the first number, or ends in the second one.
        assert_eq!(colored_lines("FF;\nb"), [2, 3]);
        assert_eq!(colored_lines("b: 0xFF"), [1, 3]);
    }
}
