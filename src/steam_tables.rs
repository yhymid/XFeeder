//! Tables in Steam's RSS. The site has them as blocks in each other,
//! `<div class="bb_table"><div class="bb_table_tr"><div class="bb_table_td">`,
//! so every cell was a line of its own: the schedule of a PUBG tournament was
//! a hundred lines of hours (115 entries of 41 of the saved Steam feeds). As a
//! `<table>` they take the way of all others (`text::render_tables`).
use crate::text::{TagFinder, strip_html};

/// `html` with these tables as `<table>`; `None`: it has none.
pub(crate) fn as_tables(html: &str) -> Option<String> {
    if !html.contains("bb_table") {
        return None;
    }
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    // What each open `<div>` is now, and where the text of the cell begins.
    let mut open: Vec<&str> = Vec::new();
    let mut cell = 0;
    let mut tags = TagFinder::new(html);
    while let Some(tag) = tags.next(None, |name| name == b"div", |_| true) {
        out.push_str(&html[last..tag.start]);
        last = tag.end;
        let text = &html[tag.clone()];
        if text.starts_with("</") {
            let name = open.pop().unwrap_or("div");
            if name.starts_with('t') && name.len() == 2 && name != "tr" {
                let on_one_line = short(&out[cell..]);
                if let Some(line) = on_one_line {
                    out.truncate(cell);
                    out.push_str(&line);
                }
            }
            out.push_str(&format!("</{name}>"));
            continue;
        }
        let name = match text {
            _ if text.contains("bb_table_tr") => "tr",
            _ if text.contains("bb_table_th") => "th",
            _ if text.contains("bb_table_td") => "td",
            _ if text.contains("bb_table") => "table",
            _ => {
                open.push("div");
                out.push_str(text);
                continue;
            }
        };
        open.push(name);
        out.push_str(&format!("<{name}>"));
        cell = out.len();
    }
    out.push_str(&html[last..]);
    Some(out)
}

/// The paragraphs of a cell as one, when they are a few words ("Qualifying
/// Stage⏎(1 day)"): else the table would count as a layout. One that has a
/// title in bold above its text is a card, and stays.
fn short(cell: &str) -> Option<String> {
    const FEW: usize = 80;
    let breaks = cell.matches("<p").count() + cell.matches("<br").count();
    let blocks = [
        "<img",
        "<ul",
        "<ol",
        "<table",
        "<blockquote",
        "<pre",
        "<iframe",
    ];
    if breaks < 2 || blocks.iter().any(|tag| cell.contains(tag)) {
        return None;
    }
    let text = strip_html(cell);
    if text.chars().count() > FEW {
        return None;
    }
    let bold = |part: &str| part.contains("<b>") || part.contains("<strong");
    let marked = cell.replace("<p", "\0<p").replace("<br", "\0<br");
    let mut parts = marked
        .split('\0')
        .filter(|part| !strip_html(part).trim().is_empty());
    let first = parts.next().is_some_and(bold);
    if first && !parts.all(bold) {
        return None;
    }
    let mut line = String::with_capacity(cell.len());
    let mut rest = cell;
    while let Some(at) = rest.find('<') {
        let end = rest[at..].find('>').map_or(rest.len(), |end| at + end + 1);
        let tag = &rest[at..end];
        let name = tag[1..].trim_start_matches('/');
        let name = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
        line.push_str(&rest[..at]);
        line.push_str(match name {
            Some("p" | "br") => " ",
            _ => tag,
        });
        rest = &rest[end..];
    }
    Some(line + rest)
}

#[cfg(test)]
mod tests {
    use crate::text::html_to_rich;

    fn row(name: &str, cells: &[&str]) -> String {
        let cells: String = cells
            .iter()
            .map(|cell| {
                format!("<div class=\"bb_table_{name}\"><p class=\"bb_paragraph\">{cell}</p></div>")
            })
            .collect();
        format!("<div class=\"bb_table_tr\">{cells}</div>")
    }

    #[test]
    fn a_table_is_rows_again() {
        let table = format!(
            "<p>Before.</p><div class=\"bb_table\">{}{}{}</div><p>After.</p>",
            row(
                "th",
                &[
                    "",
                    "<b>Dec 1</b>",
                    "Dec 2</p><p class=\"bb_paragraph\">(Day 1)"
                ]
            ),
            row("td", &["Open", "02:00", "–"]),
            row(
                "td",
                &[
                    "Close",
                    "10:59",
                    "<a href=\"https://a.example/x\">12:59</a>"
                ]
            ),
        );
        assert_eq!(
            html_to_rich(&table),
            "Before.\n**Open** — Dec 1: 02:00 · Dec 2 (Day 1): –\n\
             **Close** — Dec 1: 10:59 · Dec 2 (Day 1): [12:59](https://a.example/x)\nAfter."
        );
        // Cards: a title and a text in each cell.
        let card = "<b>Su-22M4 (Iran)</b></p><p>An event vehicle";
        let cards = format!(
            "<div class=\"bb_table\">{}{}</div>",
            row("td", &[card, card]),
            row("td", &[card, card])
        );
        assert_eq!(
            html_to_rich(&cards),
            ["**Su-22M4 (Iran)**\nAn event vehicle"; 4].join("\n\n")
        );
        // One cell around a text is a frame; other blocks stay what they are.
        let frame = "<div class=\"bb_table\"><div class=\"bb_table_tr\"><div class=\"bb_table_td\">\
                     <p class=\"bb_paragraph\">A first sentence that is long enough to be one of its own.</p>\
                     <p class=\"bb_paragraph\">And a second one that begins a paragraph after it.</p></div></div></div>\
                     <div class=\"bb_h1\">Title</div><div>Text</div>";
        assert_eq!(
            html_to_rich(frame),
            "A first sentence that is long enough to be one of its own.\n\
             And a second one that begins a paragraph after it.\n\n**Title**\nText"
        );
        // Without its ends.
        let cut = &table[..table.find("10:59").unwrap()];
        assert!(
            html_to_rich(cut).ends_with("Close"),
            "{}",
            html_to_rich(cut)
        );
    }
}
