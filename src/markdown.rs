//! GitHub's Markdown as HTML: issues, releases and comments of its API come
//! as they were written, while its Atom feeds have them as HTML. As HTML they
//! take the same way to the post as every feed's text (`text::html_to_rich`),
//! with its clean-up.
//!
//! What people write there, not all of CommonMark: headings, lists (nested,
//! with check boxes), quotes and alerts, tables, code, links and pictures,
//! emphasis, bare addresses, `#123`, `:tada:`. HTML in between stays HTML. A
//! line break is one, as in GitHub's comments.
//!
//! In the files of a documentation (`document`) it is not: their lines are
//! wrapped, and `#123` is no issue.

use std::fmt::Write as _;

/// How deep lists, quotes and emphasis may stand in each other.
const DEEPEST: usize = 8;

/// `markdown`, written in the repository `repo` (`OWNER/NAME`), as HTML.
pub fn html(markdown: &str, repo: &str) -> String {
    Page::Comment { repo }.html(markdown)
}

/// `markdown`, a part of the file at the address `base`, as HTML.
pub fn document(markdown: &str, base: &str) -> String {
    Page::File { base }.html(markdown)
}

/// What a post could show of it: whole lines up to 12,000 bytes. (A body can
/// have ten times that, and a text of nothing but brackets takes a time that
/// grows with the square of its length.)
fn start(markdown: &str) -> &str {
    const ENOUGH: usize = 12_000;
    if markdown.len() <= ENOUGH {
        return markdown;
    }
    let mut end = ENOUGH;
    while !markdown.is_char_boundary(end) {
        end -= 1;
    }
    let cut = &markdown[..end];
    cut.rfind('\n').map_or(cut, |line| &cut[..line])
}

/// Without `<!-- … -->`, which issue templates are full of. One that does not
/// end hides the rest, as on GitHub.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        rest = rest[at..].split_once("-->").map_or("", |(_, rest)| rest);
    }
    out + rest
}

/// Where a text stands.
enum Page<'a> {
    /// A comment, a release or an issue on GitHub.
    Comment { repo: &'a str },
    /// A file that a site serves.
    File { base: &'a str },
}

/// How far a line is indented (a tab is four).
fn indent(line: &str) -> usize {
    let mut width = 0;
    for c in line.chars() {
        match c {
            ' ' => width += 1,
            '\t' => width += 4,
            _ => break,
        }
    }
    width
}

/// `line` without up to `width` of its indentation.
fn dedent(line: &str, width: usize) -> &str {
    let mut left = width;
    for (at, c) in line.char_indices() {
        match c {
            ' ' if left >= 1 => left -= 1,
            '\t' if left >= 1 => left = left.saturating_sub(4),
            _ => return &line[at..],
        }
    }
    ""
}

/// The marker of a list item and what follows it: `- a`, `12. b`.
fn item(line: &str) -> Option<(bool, &str)> {
    let line = line.trim_start();
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let (ordered, end) = match line.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => (false, 1),
        b'.' | b')' if (1..=9).contains(&digits) => (true, digits + 1),
        _ => return None,
    };
    let rest = &line[end..];
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((ordered, rest))
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    let mark = line.chars().next().filter(|c| "-*_".contains(*c));
    mark.is_some_and(|mark| {
        line.chars().all(|c| c == mark || c == ' ') && line.matches(mark).count() >= 3
    })
}

fn heading(line: &str) -> Option<&str> {
    let line = line.trim();
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let text = &line[level..];
    ((1..=6).contains(&level) && (text.is_empty() || text.starts_with([' ', '\t'])))
        .then(|| text.trim().trim_end_matches('#').trim_end())
}

fn fence(line: &str) -> Option<&'static str> {
    let line = line.trim_start();
    ["```", "~~~"].into_iter().find(|f| line.starts_with(f))
}

/// The line between a table's head and its rows: `| --- | :-: |`.
fn is_table_line(line: &str) -> bool {
    let line = line.trim();
    line.contains('-')
        && line.contains('|')
        && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// A line that begins a block of HTML.
fn is_html(line: &str) -> bool {
    const BLOCKS: [&str; 18] = [
        "blockquote",
        "center",
        "details",
        "div",
        "figure",
        "hr",
        "li",
        "ol",
        "p",
        "picture",
        "pre",
        "summary",
        "table",
        "tbody",
        "td",
        "th",
        "tr",
        "ul",
    ];
    let Some(name) = line.trim_start().strip_prefix('<') else {
        return false;
    };
    let name = name.strip_prefix('/').unwrap_or(name);
    let name = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    let titled = |name: &str| name.len() == 2 && name.starts_with(['h', 'H']);
    BLOCKS.iter().any(|tag| tag.eq_ignore_ascii_case(name)) || titled(name)
}

/// Whether `line` begins something else than the paragraph before it.
fn begins_block(line: &str) -> bool {
    line.trim().is_empty()
        || heading(line).is_some()
        || fence(line).is_some()
        || is_rule(line)
        || line.trim_start().starts_with('>')
        || item(line).is_some()
}

/// Whether `line` ends the paragraph that stands before it. (A number does
/// only when it is the first: "in\n2026. More" goes on.)
fn ends_paragraph(line: &str) -> bool {
    let number = item(line).is_some_and(|(ordered, text)| {
        ordered && (text.trim().is_empty() || !line.trim_start().starts_with(['1', '0']))
    });
    begins_block(line) && !number
}

impl Page<'_> {
    fn html(&self, markdown: &str) -> String {
        let text = without_comments(start(markdown));
        let lines: Vec<&str> = text.lines().collect();
        let mut out = String::with_capacity(text.len() + text.len() / 4);
        self.blocks(&lines, &mut out, 0);
        out
    }

    /// The lines of a paragraph.
    fn lines(&self, lines: &[&str], out: &mut String, depth: usize) {
        for (at, line) in lines.iter().enumerate() {
            if at > 0 {
                let before = lines[at - 1];
                let wrapped = matches!(self, Page::File { .. })
                    && !before.ends_with("  ")
                    && !before.ends_with('\\');
                out.push_str(if wrapped { " " } else { "<br>" });
            }
            let line = line.trim();
            let last = at + 1 == lines.len();
            let line = line.strip_suffix('\\').filter(|_| !last).unwrap_or(line);
            self.inline(line, out, depth);
        }
    }

    fn blocks(&self, lines: &[&str], out: &mut String, depth: usize) {
        let mut at = 0;
        while at < lines.len() {
            let line = lines[at];
            if line.trim().is_empty() {
                at += 1;
            } else if let Some(mark) = fence(line) {
                let width = indent(line);
                let end = lines[at + 1..]
                    .iter()
                    .position(|l| l.trim().starts_with(mark))
                    .map_or(lines.len(), |n| at + 1 + n);
                out.push_str("<pre>");
                for code in &lines[at + 1..end] {
                    escape(dedent(code, width), out);
                    out.push('\n');
                }
                out.push_str("</pre>");
                at = end + 1;
            } else if let Some(text) = heading(line) {
                out.push_str("<h3>");
                self.inline(text, out, depth);
                out.push_str("</h3>");
                at += 1;
            } else if is_rule(line) {
                out.push_str("<hr>");
                at += 1;
            } else if line.trim_start().starts_with('>') {
                let quoted = lines[at..]
                    .iter()
                    .take_while(|l| l.trim_start().starts_with('>'))
                    .count();
                let inner: Vec<&str> = lines[at..at + quoted]
                    .iter()
                    .map(|l| {
                        let l = &l.trim_start()[1..];
                        l.strip_prefix(' ').unwrap_or(l)
                    })
                    .collect();
                self.quote(&inner, out, depth);
                at += quoted;
            } else if lines.get(at + 1).is_some_and(|l| is_table_line(l)) && line.contains('|') {
                at += self.table(&lines[at..], out, depth);
            } else if item(line).is_some() {
                at += self.list(&lines[at..], out, depth);
            } else if is_html(line) {
                // As it is, up to an empty line.
                let end = lines[at..].iter().take_while(|l| !l.trim().is_empty());
                for raw in end {
                    out.push_str(raw);
                    out.push('\n');
                    at += 1;
                }
            } else {
                at += self.paragraph(&lines[at..], out, depth);
            }
        }
    }

    fn paragraph(&self, lines: &[&str], out: &mut String, depth: usize) -> usize {
        let underline = |l: &str| {
            let l = l.trim();
            !l.is_empty() && (l.bytes().all(|b| b == b'=') || l.bytes().all(|b| b == b'-'))
        };
        let more = lines[1..]
            .iter()
            .take_while(|l| !ends_paragraph(l) && !underline(l))
            .count();
        let text = &lines[..=more];
        // A line of `===` or `---` makes a heading of the one above it.
        let titled = more == 0 && lines.get(1).is_some_and(|l| underline(l));
        let tag = if titled { "h3" } else { "p" };
        let _ = write!(out, "<{tag}>");
        self.lines(text, out, depth);
        let _ = write!(out, "</{tag}>");
        text.len() + usize::from(titled)
    }

    /// A quote, or one of GitHub's alerts: `> [!NOTE]`.
    fn quote(&self, lines: &[&str], out: &mut String, depth: usize) {
        if depth >= DEEPEST {
            return;
        }
        out.push_str("<blockquote>");
        let kind = lines.first().map(|l| l.trim());
        let alert = kind
            .and_then(|l| l.strip_prefix("[!")?.strip_suffix(']'))
            .filter(|kind| kind.len() > 1 && kind.bytes().all(|b| b.is_ascii_alphabetic()));
        if let Some(kind) = alert {
            let (first, rest) = kind.split_at(1);
            let (first, rest) = (first.to_uppercase(), rest.to_lowercase());
            let _ = write!(out, "<p><strong>{first}{rest}</strong></p>");
        }
        self.blocks(&lines[usize::from(alert.is_some())..], out, depth + 1);
        out.push_str("</blockquote>");
    }

    fn table(&self, lines: &[&str], out: &mut String, depth: usize) -> usize {
        let rows = lines
            .iter()
            .take_while(|l| l.contains('|') && !l.trim().is_empty())
            .count();
        out.push_str("<table>");
        for (at, row) in lines[..rows].iter().enumerate() {
            if at == 1 {
                continue;
            }
            let row = row.trim();
            let row = row.strip_prefix('|').unwrap_or(row);
            let row = row.strip_suffix('|').unwrap_or(row);
            let cell = if at == 0 { "th" } else { "td" };
            out.push_str("<tr>");
            for text in row.split('|') {
                let _ = write!(out, "<{cell}>");
                self.inline(text.trim(), out, depth);
                let _ = write!(out, "</{cell}>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
        rows
    }

    /// A list with all that belongs to its items; returns its length.
    fn list(&self, lines: &[&str], out: &mut String, depth: usize) -> usize {
        let base = indent(lines[0]);
        let ordered = item(lines[0]).is_some_and(|(ordered, _)| ordered);
        let tag = if ordered { "ol" } else { "ul" };
        let _ = write!(out, "<{tag}>");
        let mut at = 0;
        while at < lines.len() {
            let line = lines[at];
            let Some((kind, text)) = item(line).filter(|_| !is_rule(line)) else {
                break;
            };
            if kind != ordered && at > 0 || indent(line) + 1 < base {
                break;
            }
            // What is indented more than the marker is inside the item, and
            // so is a line right after it that begins nothing new.
            let own = indent(line);
            let mut inner = vec![text.trim_start()];
            let mut end = at + 1;
            while let Some(next) = lines.get(end) {
                let empty = next.trim().is_empty();
                let deeper = !empty && indent(next) > own + usize::from(item(next).is_some());
                let goes_on = !empty && !lines[end - 1].trim().is_empty() && !begins_block(next);
                let after = lines[end..].iter().find(|l| !l.trim().is_empty());
                let resumes = empty && after.is_some_and(|l| indent(l) > own + 1);
                if !(deeper || goes_on || resumes) {
                    break;
                }
                inner.push(dedent(next, own + 2));
                end += 1;
            }
            out.push_str("<li>");
            self.item(&inner, out, depth);
            out.push_str("</li>");
            at = end;
            // An empty line between two items.
            let gap = lines[at..]
                .iter()
                .take_while(|l| l.trim().is_empty())
                .count();
            let next = lines.get(at + gap);
            if gap > 0 && next.is_some_and(|l| item(l).is_some() && indent(l) + 1 >= base) {
                at += gap;
            }
        }
        let _ = write!(out, "</{tag}>");
        at
    }

    fn item(&self, lines: &[&str], out: &mut String, depth: usize) {
        let mut first = lines[0];
        for (mark, sign) in [("[ ] ", "☐ "), ("[x] ", "☑ "), ("[X] ", "☑ ")] {
            if let Some(rest) = first.strip_prefix(mark) {
                out.push_str(sign);
                first = rest;
                break;
            }
        }
        // Its first lines without a paragraph around them.
        let own = lines[1..].iter().take_while(|l| !ends_paragraph(l)).count();
        if heading(first).is_some() || fence(first).is_some() {
            if depth < DEEPEST {
                self.blocks(lines, out, depth + 1);
            }
            return;
        }
        let mut text = vec![first];
        text.extend(&lines[1..=own]);
        self.lines(&text, out, depth);
        if depth < DEEPEST {
            self.blocks(&lines[own + 1..], out, depth + 1);
        }
    }

    /// Text between blocks.
    fn inline(&self, text: &str, out: &mut String, depth: usize) {
        let bytes = text.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let rest = &text[at..];
            let before = text[..at].chars().next_back();
            let next = match bytes[at] {
                b'\\' => bytes
                    .get(at + 1)
                    .filter(|b| b.is_ascii_punctuation())
                    .map(|_| {
                        escape(&rest[1..2], out);
                        2
                    }),
                b'`' => code(rest, out),
                b'!' => picture(rest).map(|(alt, url, length)| {
                    let _ = write!(out, "<img src=\"{}\" alt=\"", attribute(&self.raw(url)));
                    out.push_str(&attribute(alt));
                    out.push_str("\">");
                    length
                }),
                b'[' => link(rest).map(|(shown, url, length)| {
                    self.link(url, out, |page, out| match depth < DEEPEST {
                        true => page.inline(shown, out, depth + 1),
                        false => escape(shown, out),
                    });
                    length
                }),
                b'<' => tag(rest).inspect(|&length| {
                    let inside = &rest[1..length - 1];
                    if inside.starts_with("http") {
                        out.push_str(&escaped(inside));
                    } else {
                        out.push_str(&rest[..length]);
                    }
                }),
                b'&' => entity(rest).inspect(|&length| {
                    out.push_str(&rest[..length]);
                }),
                b'*' | b'_' | b'~' if depth < DEEPEST => self.emphasis(rest, before, out, depth),
                b'h' if !before.is_some_and(char::is_alphanumeric) => self.address(rest, out),
                b'#' if !before.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '&') => {
                    self.number(rest, out)
                }
                b':' => emoji(rest).map(|(sign, length)| {
                    out.push_str(sign);
                    length
                }),
                _ => None,
            };
            at += next.unwrap_or_else(|| {
                // Up to the next character that may mean something.
                let first = rest.chars().next().map_or(1, char::len_utf8);
                let plain = rest[first..]
                    .find(['\\', '`', '!', '[', '<', '&', '*', '_', '~', 'h', '#', ':'])
                    .map_or(rest.len(), |n| first + n);
                escape(&rest[..plain], out);
                plain
            });
        }
    }

    fn emphasis(
        &self,
        text: &str,
        before: Option<char>,
        out: &mut String,
        depth: usize,
    ) -> Option<usize> {
        let mark = text.chars().next()?;
        let run = text.chars().take_while(|c| *c == mark).count();
        let tags: &[&str] = match (mark, run) {
            ('~', 2) => &["del"],
            ('~', _) => return None,
            (_, 1) => &["em"],
            (_, 2) => &["strong"],
            (_, 3) => &["strong", "em"],
            _ => return None,
        };
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let inner = &text[run..];
        if inner.starts_with(char::is_whitespace) || mark == '_' && word(before) {
            return None;
        }
        // The first run of the same length that can end it.
        let mut from = 0;
        let end = loop {
            let at = from + inner[from..].find(mark)?;
            let length = inner[at..].chars().take_while(|c| *c == mark).count();
            let (left, right) = (
                inner[..at].chars().next_back(),
                inner[at + length..].chars().next(),
            );
            let ends = length == run
                && left.is_some_and(|c| !c.is_whitespace() && c != '\\')
                && !(mark == '_' && word(right));
            if ends {
                break at;
            }
            from = at + length;
        };
        for tag in tags {
            let _ = write!(out, "<{tag}>");
        }
        self.inline(&inner[..end], out, depth + 1);
        for tag in tags.iter().rev() {
            let _ = write!(out, "</{tag}>");
        }
        Some(run + end + run)
    }

    fn link(&self, url: &str, out: &mut String, shown: impl Fn(&Self, &mut String)) {
        // (`#heading` leads to a place in the same text.)
        if url.starts_with('#') || url.is_empty() {
            return shown(self, out);
        }
        let _ = write!(out, "<a href=\"{}\">", attribute(&self.page(url)));
        shown(self, out);
        out.push_str("</a>");
    }

    /// A page's address: relative ones are files of the repository.
    fn page(&self, url: &str) -> String {
        if url.contains("://") || url.starts_with("mailto:") {
            return url.to_string();
        }
        match self {
            Page::Comment { .. } if url.starts_with('/') => format!("https://github.com{url}"),
            Page::Comment { repo } => format!("https://github.com/{repo}/blob/HEAD/{url}"),
            Page::File { base } => joined(base, url),
        }
    }

    /// A picture's address.
    fn raw(&self, url: &str) -> String {
        match self {
            _ if url.contains("://") => url.to_string(),
            Page::Comment { repo } => {
                let file = url.trim_start_matches("./").trim_start_matches('/');
                format!("https://raw.githubusercontent.com/{repo}/HEAD/{file}")
            }
            Page::File { base } => joined(base, url),
        }
    }

    /// `#123`.
    fn number(&self, text: &str, out: &mut String) -> Option<usize> {
        let Page::Comment { repo } = self else {
            return None;
        };
        let digits = text[1..].bytes().take_while(u8::is_ascii_digit).count();
        let ends = |b: Option<&u8>| b.is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
        if !(1..=9).contains(&digits) || !ends(text.as_bytes().get(1 + digits)) {
            return None;
        }
        let number = &text[..=digits];
        let _ = write!(
            out,
            "<a href=\"https://github.com/{repo}/issues/{}\">{number}</a>",
            &number[1..]
        );
        Some(1 + digits)
    }

    /// A bare address. One of an issue, a commit or a comparison on GitHub is
    /// shown as GitHub does: `#123`, `6cebcde`, `v1.0...v1.1`.
    fn address(&self, text: &str, out: &mut String) -> Option<usize> {
        if !(text.starts_with("https://") || text.starts_with("http://")) {
            return None;
        }
        let end = text
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '"'))
            .unwrap_or(text.len());
        let mut url = &text[..end];
        loop {
            let shorter = url.trim_end_matches(['.', ',', ':', ';', '!', '?', '\'', '*', '_', '~']);
            let open = shorter.matches('(').count() < shorter.matches(')').count();
            let shorter = match shorter.strip_suffix(')') {
                Some(inside) if open => inside,
                _ => shorter,
            };
            if shorter.len() == url.len() {
                break;
            }
            url = shorter;
        }
        let path = url.strip_prefix("https://github.com/").unwrap_or("");
        let parts: Vec<&str> = path.split('/').collect();
        let short = match parts.as_slice() {
            [owner, name, kind, what] if !what.contains(['?', '#']) => {
                let repo = format!("{owner}/{name}");
                let own =
                    matches!(self, Page::Comment { repo: own } if repo.eq_ignore_ascii_case(own));
                let of = if own { "" } else { &repo };
                match *kind {
                    "issues" | "pull" | "discussions"
                        if what.bytes().all(|b| b.is_ascii_digit()) =>
                    {
                        Some(format!("{of}#{what}"))
                    }
                    "commit" if what.len() == 40 => Some(match of {
                        "" => what[..7].to_string(),
                        of => format!("{of}@{}", &what[..7]),
                    }),
                    "compare" => Some(what.to_string()),
                    _ => None,
                }
            }
            _ => None,
        };
        match short {
            Some(short) => {
                let _ = write!(out, "<a href=\"{}\">", attribute(url));
                escape(&short, out);
                out.push_str("</a>");
            }
            None => escape(url, out),
        }
        Some(url.len())
    }
}

fn joined(base: &str, address: &str) -> String {
    let base = url::Url::parse(base).ok();
    base.and_then(|base| base.join(address).ok())
        .map_or_else(|| address.to_string(), String::from)
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape(text, &mut out);
    out
}

fn attribute(text: &str) -> String {
    // (An address may have its `&` escaped already.)
    text.replace("&amp;", "&")
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// `` `code` ``, with any number of backticks around it.
fn code(text: &str, out: &mut String) -> Option<usize> {
    let run = text.bytes().take_while(|&b| b == b'`').count();
    let mut from = run;
    let end = loop {
        let at = from + text[from..].find('`')?;
        let length = text[at..].bytes().take_while(|&b| b == b'`').count();
        if length == run {
            break at;
        }
        from = at + length;
    };
    out.push_str("<code>");
    escape(text[run..end].trim(), out);
    out.push_str("</code>");
    Some(end + run)
}

/// `[text](address "title")` at the start of `text`: the text, the address
/// and the length of all.
fn link(text: &str) -> Option<(&str, &str, usize)> {
    let mut open = 0;
    let mut skip = false;
    let close = text.char_indices().find_map(|(at, c)| {
        match c {
            _ if skip => skip = false,
            '\\' => skip = true,
            '[' => open += 1,
            ']' => open -= 1,
            _ => {}
        }
        (open == 0).then_some(at)
    })?;
    let rest = text[close + 1..].strip_prefix('(')?;
    let mut open = 1;
    let end = rest.char_indices().find_map(|(at, c)| {
        match c {
            '(' => open += 1,
            ')' => open -= 1,
            _ => {}
        }
        (open == 0).then_some(at)
    })?;
    let address = rest[..end].trim();
    // `(address "a title")`
    let address = address.split_whitespace().next().unwrap_or("");
    let address = address.trim_start_matches('<').trim_end_matches('>');
    Some((&text[1..close], address, close + 1 + 1 + end + 1))
}

fn picture(text: &str) -> Option<(&str, &str, usize)> {
    let (alt, url, length) = link(text.strip_prefix('!').filter(|t| t.starts_with('['))?)?;
    Some((alt, url, length + 1))
}

/// The length of the HTML tag, or of the address in `<…>`, that `text` starts
/// with.
fn tag(text: &str) -> Option<usize> {
    let end = text.find('>')?;
    let inside = &text[1..end];
    let name = inside.strip_prefix('/').unwrap_or(inside);
    let is_tag = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && !inside.contains(['<', '\n'])
        && (!name.contains("://") || name.starts_with("http") || name.contains(['=', ' ']));
    // `Vec<String>` is code without backticks, `a<b> c` too: HTML that people
    // write in Markdown is one of these.
    const TAGS: [&str; 41] = [
        "a",
        "abbr",
        "b",
        "blockquote",
        "br",
        "center",
        "code",
        "del",
        "details",
        "div",
        "em",
        "figure",
        "font",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "i",
        "img",
        "ins",
        "kbd",
        "li",
        "ol",
        "p",
        "picture",
        "pre",
        "s",
        "samp",
        "source",
        "span",
        "strong",
        "sub",
        "summary",
        "sup",
        "table",
        "td",
        "ul",
        "video",
    ];
    const MORE: [&str; 6] = ["q", "tbody", "th", "thead", "tr", "u"];
    let word: String = name
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let known = TAGS.contains(&word.as_str()) || MORE.contains(&word.as_str());
    let address = name.starts_with("http://") || name.starts_with("https://");
    (is_tag && (known || address && !name.contains(' '))).then_some(end + 1)
}

/// `&amp;`, `&#39;`.
fn entity(text: &str) -> Option<usize> {
    let end = text.find(';').filter(|end| (2..=10).contains(end))?;
    let name = text[1..end].strip_prefix('#').unwrap_or(&text[1..end]);
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(end + 1)
}

/// `:tada:`, the ones that release notes and commit messages use.
fn emoji(text: &str) -> Option<(&'static str, usize)> {
    let end = 1 + text.get(1..)?.find(':').filter(|n| (2..=30).contains(n))?;
    let sign = match &text[1..end] {
        "adhesive_bandage" => "🩹",
        "alien" => "👽",
        "ambulance" => "🚑",
        "arrow_down" => "⬇️",
        "arrow_up" => "⬆️",
        "art" => "🎨",
        "beetle" => "🪲",
        "bookmark" => "🔖",
        "books" => "📚",
        "boom" => "💥",
        "broom" => "🧹",
        "bug" => "🐛",
        "bulb" => "💡",
        "building_construction" => "🏗️",
        "checkered_flag" => "🏁",
        "christmas_tree" => "🎄",
        "clipboard" => "📋",
        "computer" => "💻",
        "construction" => "🚧",
        "construction_worker" => "👷",
        "dizzy" => "💫",
        "exclamation" => "❗",
        "eyes" => "👀",
        "fire" => "🔥",
        "gear" => "⚙️",
        "gift" => "🎁",
        "globe_with_meridians" => "🌐",
        "green_heart" => "💚",
        "hammer" => "🔨",
        "hammer_and_wrench" => "🛠️",
        "heart" => "❤️",
        "heavy_check_mark" => "✔️",
        "heavy_minus_sign" => "➖",
        "heavy_plus_sign" => "➕",
        "information_source" => "ℹ️",
        "iphone" => "📱",
        "key" => "🔑",
        "link" => "🔗",
        "lipstick" => "💄",
        "lock" => "🔒",
        "loudspeaker" => "📢",
        "mag" => "🔍",
        "memo" | "pencil" => "📝",
        "new" => "🆕",
        "no_entry_sign" => "🚫",
        "package" => "📦",
        "penguin" => "🐧",
        "pencil2" => "✏️",
        "point_right" => "👉",
        "poop" => "💩",
        "pray" => "🙏",
        "pushpin" => "📌",
        "question" => "❓",
        "raised_hands" => "🙌",
        "recycle" => "♻️",
        "rewind" => "⏪",
        "rocket" => "🚀",
        "rotating_light" => "🚨",
        "scroll" => "📜",
        "shield" => "🛡️",
        "sparkles" => "✨",
        "speech_balloon" => "💬",
        "star" => "⭐",
        "tada" => "🎉",
        "test_tube" => "🧪",
        "triangular_flag_on_post" => "🚩",
        "truck" => "🚚",
        "twisted_rightwards_arrows" => "🔀",
        "warning" => "⚠️",
        "wastebasket" => "🗑️",
        "wave" => "👋",
        "wheelchair" => "♿",
        "white_check_mark" => "✅",
        "wrench" => "🔧",
        "x" => "❌",
        "zap" => "⚡",
        _ => return None,
    };
    Some((sign, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(markdown: &str) -> String {
        html(markdown, "o/r")
    }

    #[test]
    fn blocks() {
        for (markdown, expected) in [
            ("One\ntwo\n\nthree", "<p>One<br>two</p><p>three</p>"),
            ("## What's new ##\ntext", "<h3>What's new</h3><p>text</p>"),
            (
                "Title\n===\ntext\n\n---\nmore",
                "<h3>Title</h3><p>text</p><hr><p>more</p>",
            ),
            (
                "#no heading, #12",
                "<p>#no heading, <a href=\"https://github.com/o/r/issues/12\">#12</a></p>",
            ),
            (
                "- a\n- b\n  goes on\n- c",
                "<ul><li>a</li><li>b<br>goes on</li><li>c</li></ul>",
            ),
            (
                "* a\n    * deep\n    * er\n* b\n\n1. x\n2. y",
                "<ul><li>a<ul><li>deep</li><li>er</li></ul></li><li>b</li></ul><ol><li>x</li><li>y</li></ol>",
            ),
            (
                "- [ ] to do\n- [x] done",
                "<ul><li>☐ to do</li><li>☑ done</li></ul>",
            ),
            (
                "- a\n\n- b\n\nend",
                "<ul><li>a</li><li>b</li></ul><p>end</p>",
            ),
            (
                "1. x\n   ```sh\n   run <it>\n   ```\n2. y",
                "<ol><li>x<pre>run &lt;it&gt;\n</pre></li><li>y</li></ol>",
            ),
            (
                "> [!WARNING]\n> Read\n> this\n\nx",
                "<blockquote><p><strong>Warning</strong></p><p>Read<br>this</p></blockquote><p>x</p>",
            ),
            (
                "```rust\nlet a = &b; // **no**\n```\nx",
                "<pre>let a = &amp;b; // **no**\n</pre><p>x</p>",
            ),
            ("```\nnever closed", "<pre>never closed\n</pre>"),
            (
                "| a | b |\n|---|:-:|\n| 1 | `2` |\n\nx",
                "<table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td><code>2</code></td></tr></table><p>x</p>",
            ),
            (
                "<details>\n<summary>More</summary>\n\n**x**\n\n</details>",
                "<details>\n<summary>More</summary>\n<p><strong>x</strong></p></details>\n",
            ),
            ("a <!-- hidden\n\n--> b <!-- to the end", "<p>a  b</p>"),
            ("", ""),
        ] {
            assert_eq!(one(markdown), expected, "{markdown:?}");
        }
    }

    #[test]
    fn text() {
        for (markdown, expected) in [
            (
                "**b** *i* ***bi*** ~~s~~ __B__ _I_",
                "<strong>b</strong> <em>i</em> <strong><em>bi</em></strong> <del>s</del> <strong>B</strong> <em>I</em>",
            ),
            (
                "snake_case_name 2 * 3 * 4 *open",
                "snake_case_name 2 * 3 * 4 *open",
            ),
            (
                "**[a *b*](http://x.y/z?a=1&b=2 \"t\")**",
                "<strong><a href=\"http://x.y/z?a=1&amp;b=2\">a <em>b</em></a></strong>",
            ),
            (
                "[f](docs/a.md) [g](/s/t) [h](#there)",
                "<a href=\"https://github.com/o/r/blob/HEAD/docs/a.md\">f</a> <a href=\"https://github.com/s/t\">g</a> h",
            ),
            (
                "![alt](./a.png) ![b](https://x/y.png)",
                "<img src=\"https://raw.githubusercontent.com/o/r/HEAD/a.png\" alt=\"alt\"> <img src=\"https://x/y.png\" alt=\"b\">",
            ),
            ("[x] and [y][z] (w)", "[x] and [y][z] (w)"),
            (
                "``a ` b`` `<c>` `open",
                "<code>a ` b</code> <code>&lt;c&gt;</code> `open",
            ),
            (
                "\\*no\\* \\d a & b &amp; &#39; <3 Vec<String>",
                "*no* \\d a &amp; b &amp; &#39; &lt;3 Vec&lt;String&gt;",
            ),
            ("<b>x</b><br> <https://a.b/c>", "<b>x</b><br> https://a.b/c"),
            (
                "fixes #12, a#1 (#3) #4x o/x#5",
                "fixes <a href=\"https://github.com/o/r/issues/12\">#12</a>, a#1 (<a href=\"https://github.com/o/r/issues/3\">#3</a>) #4x o/x#5",
            ),
            (
                "by @me in https://github.com/o/r/pull/7.",
                "by @me in <a href=\"https://github.com/o/r/pull/7\">#7</a>.",
            ),
            (
                "https://github.com/a/b/issues/7 (https://github.com/o/r/compare/v1...v2)",
                "<a href=\"https://github.com/a/b/issues/7\">a/b#7</a> (<a href=\"https://github.com/o/r/compare/v1...v2\">v1...v2</a>)",
            ),
            (
                "https://github.com/o/r/commit/0123456789012345678901234567890123456789",
                "<a href=\"https://github.com/o/r/commit/0123456789012345678901234567890123456789\">0123456</a>",
            ),
            (
                "**https://x.y/a_(b)**",
                "<strong>https://x.y/a_(b)</strong>",
            ),
            (":tada: 10:30:45 :nope:", "🎉 10:30:45 :nope:"),
        ] {
            assert_eq!(one(markdown), format!("<p>{expected}</p>"), "{markdown:?}");
        }
    }

    /// The files of a documentation: their lines are wrapped.
    #[test]
    fn files() {
        for (markdown, expected) in [
            (
                "One\ntwo  \nthree\\\nfour, #12\\",
                "<p>One two<br>three<br>four, #12\\</p>",
            ),
            (
                "*   **A**: in May\n    2026. More\n    (`b`)\n\n    See [it](/docs/a#b).\n*   c",
                "<ul><li><strong>A</strong>: in May 2026. More (<code>b</code>)<p>See <a href=\"https://s.example/docs/a#b\">it</a>.</p></li><li>c</li></ul>",
            ),
            (
                "Text\n1. one\n2. two",
                "<p>Text</p><ol><li>one</li><li>two</li></ol>",
            ),
            (
                "![p](a.png) [q](../r)",
                "<p><img src=\"https://s.example/docs/a.png\" alt=\"p\"> <a href=\"https://s.example/r\">q</a></p>",
            ),
        ] {
            let html = document(markdown, "https://s.example/docs/changelog.md");
            assert_eq!(html, expected, "{markdown:?}");
        }
        // On GitHub a number does not begin a list there, either.
        assert_eq!(one("in\n2026. More"), "<p>in<br>2026. More</p>");
    }

    /// Whatever is written: an end, and no panic.
    #[test]
    fn any_text() {
        let pieces = [
            "- ", "  - ", "1. ", "> ", "#", "# ", "*", "**", "_", "`", "```\n", "[", "](", ")",
            "!", "<", "b>", "&", ";", ":", "|", "|---|\n", "\n", "\n\n", " ", "ż", "🎉",
            "https://", "x", "<!--", "-->", "\\", "~~", "\t", "---\n", "===\n", "#1",
        ];
        let mut seed = 7u64;
        for _ in 0..4000 {
            let mut text = String::new();
            for _ in 0..24 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
            }
            one(&text);
            document(&text, "https://s.example/a.md");
        }
        one(&"> ".repeat(5000));
        one(&"- ".repeat(5000));
        one(&"*a ".repeat(5000));
        let started = std::time::Instant::now();
        for text in ["[", "*a ", "`", "![", "<b", "&a", "_a_ ", "https://a.b/((("] {
            one(&text.repeat(100_000));
        }
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}
