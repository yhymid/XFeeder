//! Only the beginning of a long text is shown: 500 characters in a summary,
//! 4,000 in a post. Feeds with whole articles have many times that, and all
//! entries of a feed are read again when one of them is new. So the HTML is
//! read up to a place where the text before it is the same with or without
//! the rest.
//!
//! Such a place is the end of a paragraph, a line or a list item that is in
//! none of the elements that are read as a whole (a link, a table, a quote,
//! code). After an element that is never closed there is none, and then all
//! of the HTML is read. A rule that compares two parts of a text (whether its
//! captions are more than a small part of it) compares what is read.
use crate::js;
use crate::text::next_byte;

/// What is made of the HTML.
#[derive(Clone, Copy, PartialEq)]
pub enum For {
    /// [`crate::text::html_to_text`]
    Summary,
    /// [`crate::text::html_to_rich`]
    Post,
}

/// `make` of the first part of `html` when its text has more than `most`
/// UTF-16 units, so that the reader cuts it anyway, else of all of it.
pub fn text_of(html: &str, most: usize, what: For, make: impl Fn(&str) -> String) -> String {
    let mut wanted = most + most / 16 + 200;
    // (Nothing is saved when nearly all of it has to be read.)
    while let Some(part) = of(html, wanted, what).filter(|part| part.len() < html.len() / 16 * 15) {
        let text = make(part);
        if is_enough(&text, most) {
            return text;
        }
        wanted *= 2;
    }
    make(html)
}

/// Whether a text is long enough without its last lines when they are short:
/// a large first letter, a commit's number or the title of a table of contents
/// are read together with what comes after them.
fn is_enough(mut text: &str, most: usize) -> bool {
    const SHORT: usize = 160;
    for _ in 0..2 {
        let (before, last) = text.rsplit_once('\n').unwrap_or(("", text));
        if last.len() > SHORT {
            break;
        }
        text = before;
    }
    !js::fits16(text, most + 10)
}

/// Elements that are read as a whole.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// These three for a summary, too.
    Pre,
    Script,
    Style,
    Link,
    Quote,
    Heading,
    Bold,
    Strike,
    Code,
    Table,
    Figure,
    Caption,
    Menu,
    Button,
    Select,
    Drawing,
    Video,
    Audio,
    Canvas,
    Term,
    Raised,
    Lowered,
    Formula,
}

/// Elements known by their class, each open until the next end of a tag that
/// can be its own.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    Spoiler,
    Heading,
    Clock,
    Caption,
}

/// The first part of `html`, up to the first place to cut it after `wanted`
/// UTF-16 units of text. `None`: there is none, or its elements are not one
/// in another and it depends on the rest what becomes of them.
fn of(html: &str, wanted: usize, what: For) -> Option<&str> {
    let bytes = html.as_bytes();
    if bytes.len() <= wanted {
        return None;
    }
    let post = what == For::Post;
    // (Its spans, one in another, are left out as a whole.)
    if post && html.contains("katex-html") {
        return None;
    }
    // Steam's tables, blocks in each other, are none of the kinds.
    let has_table = post && html.contains("bb_table");
    let table = has_table.then(|| html.find("bb_table")).flatten();
    let table = table.unwrap_or(html.len());
    let mut open: Vec<Kind> = Vec::new();
    // And how many elements were open around it.
    let mut class: Option<(Class, usize)> = None;
    // A list of terms is one only when there is a term.
    let (mut list, mut term) = (false, false);
    // Text up to here, and where the next piece of it begins.
    let (mut units, mut text) = (0, 0);
    // The end of the last tag.
    let mut tag = 0;
    let mut from = 0;
    while let Some(at) = next_byte(html, from, b'<') {
        from = at + 1;
        if at > text && !matches!(open.last(), Some(Kind::Script | Kind::Style)) {
            units += js::len16(&html[text..at]);
        }
        text = text.max(at);
        let closes = bytes.get(at + 1) == Some(&b'/');
        let start = at + 1 + usize::from(closes);
        let Some(first) = bytes.get(start) else {
            break;
        };
        if !first.is_ascii_alphabetic() && !matches!(first, b'!' | b'?') {
            continue;
        }
        // A tag in another (`title="<b>…"`) is read in more than one way.
        if at < tag {
            return None;
        }
        if html[at..].starts_with("<!--") {
            text = after(html, at + 4, "-->")?;
            continue;
        }
        if *first == b'?' && !closes {
            text = after(html, at + 2, "?>")?;
            continue;
        }
        let word = |byte: &&u8| byte.is_ascii_alphanumeric() || **byte == b'_';
        let name_end = start + bytes[start..].iter().take_while(word).count();
        tag = next_byte(html, name_end, b'>')? + 1;
        text = text.max(tag);
        let attributes = &html[name_end..tag - 1];
        // An end with something in it (`</pre-wrap>`) is none for the rules.
        if closes && !attributes.trim().is_empty() {
            continue;
        }
        let mut lower = [0u8; 10];
        let length = (name_end - start).min(lower.len());
        for (to, byte) in lower.iter_mut().zip(&bytes[start..start + length]) {
            *to = byte.to_ascii_lowercase();
        }
        let name = &lower[..length];
        if name_end - start > length && !name.starts_with(b"table") {
            continue;
        }
        match kind(name) {
            Some(kind) if !post && !matches!(kind, Kind::Pre | Kind::Script | Kind::Style) => {}
            Some(Kind::Link) if !closes && !has_ends(attributes) => return None,
            Some(kind) if !closes => open.push(kind),
            Some(kind) if open.last() == Some(&kind) => {
                open.pop();
            }
            Some(kind) if open.contains(&kind) => return None,
            _ => {}
        }
        if post {
            list |= matches!(name, b"dl" | b"dd");
            term |= name == b"dt";
            match (class, by_class(name, attributes)) {
                (Some((known, around)), None) if closes && ends_class(name, known) => {
                    if around != open.len() {
                        return None;
                    }
                    class = None;
                }
                (None, Some(new)) if !closes => class = Some((new, open.len())),
                (Some(_), Some(_)) if !closes => return None,
                _ => {}
            }
        }
        if units >= wanted && open.is_empty() && class.is_none() && ends_a_line(name, closes) {
            // (Bold text is read in another way when there is a spoiler.)
            let same =
                !post || (term || !list) && tag <= table && !html[tag..].contains("bb_spoiler");
            return same.then(|| &html[..tag]);
        }
    }
    None
}

/// Where a comment or an instruction ends. `None` also for one with a tag in
/// it, whose end the rules can take for a part of the tag.
fn after(html: &str, start: usize, end: &str) -> Option<usize> {
    let inner = &html[start..start + html[start..].find(end)?];
    (!inner.contains('<')).then(|| start + inner.len() + end.len())
}

fn kind(name: &[u8]) -> Option<Kind> {
    Some(match name {
        b"pre" => Kind::Pre,
        b"script" => Kind::Script,
        b"style" => Kind::Style,
        b"a" => Kind::Link,
        b"blockquote" => Kind::Quote,
        [b'h', b'1'..=b'6'] => Kind::Heading,
        b"b" | b"strong" => Kind::Bold,
        b"s" | b"strike" | b"del" => Kind::Strike,
        b"code" | b"kbd" | b"samp" | b"tt" => Kind::Code,
        b"figure" => Kind::Figure,
        b"figcaption" => Kind::Caption,
        b"nav" => Kind::Menu,
        b"button" => Kind::Button,
        b"select" => Kind::Select,
        b"svg" => Kind::Drawing,
        b"video" => Kind::Video,
        b"audio" => Kind::Audio,
        b"canvas" => Kind::Canvas,
        b"dt" => Kind::Term,
        b"sup" => Kind::Raised,
        b"sub" => Kind::Lowered,
        b"math" => Kind::Formula,
        // (`<tablet>`, too: the rule looks for `<table`.)
        _ if name.starts_with(b"table") => Kind::Table,
        _ => return None,
    })
}

/// Steam's spoilers and headings, the clock of Ghost's players, the captions
/// of WordPress.
fn by_class(name: &[u8], attributes: &str) -> Option<Class> {
    match name {
        b"span" if attributes.contains("bb_spoiler") => Some(Class::Spoiler),
        b"div" if attributes.contains("bb_h") => Some(Class::Heading),
        b"span" | b"div" if attributes.contains("kg-") => Some(Class::Clock),
        b"p" | b"dd" if attributes.contains("wp-caption-") => Some(Class::Caption),
        _ => None,
    }
}

fn ends_class(name: &[u8], class: Class) -> bool {
    match class {
        Class::Spoiler => name == b"span",
        Class::Heading => name == b"div",
        Class::Clock => matches!(name, b"span" | b"div"),
        Class::Caption => matches!(name, b"p" | b"dd"),
    }
}

/// Whether the quotes around the addresses of a link end in its tag. One that
/// is missing makes all up to the next quote a part of the address.
fn has_ends(attributes: &str) -> bool {
    let names = attributes.as_bytes().windows(4).enumerate();
    let mut names = names.filter(|(_, name)| name.eq_ignore_ascii_case(b"href"));
    names.all(|(at, _)| {
        let value = attributes[at + 4..].trim_start().strip_prefix('=');
        let value = value.and_then(|value| value.trim_start().strip_prefix(['"', '\'']));
        value.is_none_or(|value| value.contains(['"', '\'']))
    })
}

/// Whether the text after a tag begins a line of its own.
fn ends_a_line(name: &[u8], closes: bool) -> bool {
    match name {
        b"br" => true,
        b"p" | b"div" | b"li" | b"ul" | b"ol" | b"blockquote" | b"table" | b"section"
        | b"article" | b"header" | b"footer" | b"pre" => closes,
        [b'h', b'1'..=b'6'] => closes,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{cut_text, html_to_rich, html_to_text};

    fn made(what: For) -> fn(&str) -> String {
        match what {
            For::Summary => html_to_text,
            For::Post => html_to_rich,
        }
    }

    #[test]
    fn the_rest_of_a_long_text_is_left_unread() {
        let paragraph = "<p>One two three four five six seven eight nine.</p>";
        let html = paragraph.repeat(100);
        for what in [For::Summary, For::Post] {
            let read = std::cell::Cell::new(0);
            let text = text_of(&html, 500, what, |part| {
                read.set(read.get() + part.len());
                made(what)(part)
            });
            assert_eq!(read.get(), 17 * paragraph.len());
            assert_eq!(cut_text(&text, 500), cut_text(&made(what)(&html), 500));
        }
        // All of it, when it is short or in one piece.
        for html in [
            paragraph.repeat(11),
            format!("<blockquote>{html}"),
            format!("<table><tr><td>{html}</td></tr></table>"),
            html.replace("<p>", "").replace("</p>", " "),
        ] {
            let end = of(&html, 500, For::Post).map(str::len);
            assert!(end.is_none_or(|end| end == html.len()), "{html:.60}");
        }
    }

    #[test]
    fn no_place_is_in_something_that_is_read_as_a_whole() {
        let p = "<p>One two three four five six seven eight nine.</p>";
        // `{}` is the place where it could end.
        for (html, what) in [
            ("<pre>{}</pre>", For::Summary),
            ("<PRE class='a'>{}</pre >", For::Summary),
            ("<!-- {} -->", For::Summary),
            ("<? {} ?>", For::Summary),
            ("<script>{}</script>", For::Summary),
            ("<a href=\"x\">{}</a>", For::Post),
            ("<a href=\"x>y</a>{}<p>\"</p><a>", For::Post),
            ("<blockquote>{}</blockquote>", For::Post),
            ("<h2>{}</h3>", For::Post),
            ("<strong>{}</strong>", For::Post),
            ("<del>{}</del>", For::Post),
            ("<table><tr><td>{}</table>", For::Post),
            ("<figure>{}</figure>", For::Post),
            ("<figcaption>{}</figcaption>", For::Post),
            ("<button>{}</button>", For::Post),
            ("<svg/>{}</svg>", For::Post),
            ("<video>{}</video>", For::Post),
            ("<dl><dt>{}</dt></dl>", For::Post),
            ("<dl>{}</dl><dt>", For::Post),
            ("x<sup>{}</sup>", For::Post),
            ("<math><mtext>{}</mtext></math>", For::Post),
            ("<span class=\"bb_spoiler\">{}</span>", For::Post),
            ("<div class=\"bb_h1\">{}</div>", For::Post),
            ("<div class=\"kg-video-time\">{}</div>", For::Post),
            ("<div class=\"bb_table\">{}</div>", For::Post),
            ("<p title=\"<b>\">{}</b>", For::Post),
        ] {
            let (before, after) = html.split_once("{}").unwrap();
            let html = format!("{p}{before}{}{after}{p}", p.repeat(5));
            let inside = p.len() + before.len()..html.len() - after.len() - p.len();
            for wanted in (0..300).step_by(9) {
                let end = of(&html, wanted, what).map(str::len);
                assert!(
                    end.is_none_or(|end| !inside.contains(&end)),
                    "{html} {end:?}"
                );
            }
        }
        // An end that is none for the rules, and one of nothing.
        assert_eq!(of("<pre><p>a</p></pre-x><p>b</p>", 1, For::Post), None);
        assert_eq!(of("<p>a</pre><p>b</p>", 1, For::Post), Some("<p>a</pre>"));
    }

    #[test]
    fn a_part_reads_like_the_whole() {
        const PIECES: [&str; 72] = [
            "<p>{} One two three four five.</p>",
            "<p>Six <b>seven</b> <a href=\"https://a.example/x\">eight</a> nine.</p>",
            "<p><strong>A title</strong></p>",
            "<b>Another</b><br>",
            "Some text and a line<br/>",
            "<li>An item with {}</li>",
            "<ul>",
            "<ol start=\"4\">",
            "</ul>",
            "</ol>",
            "<div>",
            "</div>",
            "<p>",
            "</p>",
            "\n",
            "&nbsp;",
            "\\[x\\]",
            "<h2>Heading {}</h2>",
            "<h3>",
            "</h3>",
            "<blockquote><p>Said {}</p></blockquote>",
            "<blockquote>",
            "</blockquote>",
            "<pre>let a = 1;\n  let b = 2;</pre>",
            "<pre style=\"white-space: pre-wrap\">fix: {}</pre>",
            "<pre>",
            "</pre>",
            "<a href='/rel'>{}</a>",
            "<a href=\"https://b.example/\">",
            "<a href=\"https://c.example/>",
            "<a name=\"x\">",
            "</a>",
            "\"",
            "<!-- {} -->",
            "<!--",
            "-->",
            "<!-- -->",
            "<?php {} ?>",
            "<?",
            "?>",
            "<script>if (a < b) {}</script>",
            "<style>",
            "</style>",
            "<code>x = {}</code>",
            "<s>",
            "</s>",
            "<del>old</del>",
            "<table><tr><th>A</th><td>{}</td></tr><tr><td>1</td><td>2</td></tr></table>",
            "<table>",
            "</table>",
            "<dl><dt>Name</dt><dd>{}</dd></dl>",
            "<dd>",
            "<dt>",
            "<span class=\"bb_spoiler\">{}</span>",
            "<div class=\"bb_h2\">{}</div>",
            "<div class=\"bb_table\"><div class=\"bb_table_tr\"><div class=\"bb_table_td\"><p>{}</p></div><div class=\"bb_table_td\">2</div></div></div>",
            "<div class=\"bb_table_tr\">",
            "<button>Copy</button>",
            "<nav><ul><li>{}</li></ul></nav>",
            "<video src=\"https://a.example/1.mp4\">{}</video>",
            "<iframe src=\"https://www.youtube.com/embed/Tif7gh7lTq0\"></iframe>",
            "<span title=\"<b>{}</b>\">x</span>",
            "• 7f3a037",
            "L",
            "10<sup>{}</sup>",
            "x<sub>2</sub>",
            "<sup>",
            "</sup>",
            "2<sup>N-1</sup>",
            "<math><msup><mi>x</mi><mn>2</mn></msup></math>",
            "<math>",
            "<span class=\"katex-html\"><span>{}</span></span>",
        ];
        let mut seed = 0x51ce_b00c_u64;
        let mut parts = 0;
        for _ in 0..if cfg!(debug_assertions) {
            3_000
        } else {
            60_000
        } {
            let mut html = String::new();
            for _ in 0..8 {
                html += &crate::text::tests::random_text(&mut seed, &PIECES, &[40]);
            }
            for (what, most) in [(For::Summary, 40), (For::Post, 40), (For::Post, 160)] {
                let whole = made(what)(&html);
                let text = text_of(&html, most, what, made(what));
                parts += usize::from(text.len() < whole.len());
                assert_eq!(cut_text(&text, most), cut_text(&whole, most), "{html}");
            }
        }
        assert!(parts > 500, "{parts}");
    }

    #[test]
    fn a_hostile_text_is_looked_at_once() {
        let started = std::time::Instant::now();
        for (piece, end) in [
            ("<a", ">"),
            ("<a href=\"", "\">"),
            ("<!--", "-->"),
            ("<?", "?>"),
            ("<!", ">"),
            ("<p>a</p><pre>", ""),
            ("<", ">"),
        ] {
            let html = piece.repeat(1_000_000 / piece.len()) + end;
            for what in [For::Summary, For::Post] {
                assert!(of(&html, 500, what).is_none(), "{piece}");
            }
        }
        // (0.1 s in a release build.)
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}
