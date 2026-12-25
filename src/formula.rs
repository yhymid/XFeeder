//! Superscripts, subscripts and formulas in the text of a post. Discord and
//! Telegram have none of them, so `10<sup>6</sup>` was "106" and the number
//! of a footnote a part of its word ("proton1"). Digits, signs and a few
//! letters exist as small characters (10⁶, CO₂, proton¹); what does not is
//! written as in any plain text: 2^N, d_model.

use std::borrow::Cow;

use crate::text::{Element, decode_entities, letter_after, letter_before, replace_elements};

/// The deepest elements of a formula that are read one in another.
const DEEPEST: usize = 40;

/// `html` with such elements as text.
pub(crate) fn written(html: &str) -> Cow<'_, str> {
    // KaTeX has each formula twice: the second one is only drawn.
    let html = match html.contains("katex-html") {
        true => without_drawn(html).into(),
        false => Cow::from(html),
    };
    let math = |name: &[u8]| name == b"math";
    let as_text = |math: &Element| Some(escape(&formula(math.inner)));
    let formulas = match replace_elements(&html, math, |_| true, as_text) {
        Cow::Owned(text) => Some(text),
        Cow::Borrowed(_) => None,
    };
    let html = formulas.map_or(html, Cow::from);
    match small_ones(&html) {
        Some(text) => text.into(),
        None => html,
    }
}

/// `html` without the `<span class="katex-html">` elements.
fn without_drawn(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    // How many spans are open in the one that goes.
    let mut depth = 0;
    while let Some(at) = rest.find('<') {
        let end = rest[at..].find('>').map_or(rest.len(), |end| at + end + 1);
        let tag = &rest[at..end];
        let (opens, closes) = (tag.starts_with("<span"), tag.starts_with("</span"));
        let goes = depth > 0 || opens && tag.contains("katex-html");
        if depth == 0 {
            out.push_str(&rest[..if goes { at } else { end }]);
        }
        if goes {
            depth = (depth + usize::from(opens)).saturating_sub(usize::from(closes));
        }
        rest = &rest[end..];
    }
    if depth == 0 {
        out.push_str(rest);
    }
    out
}

/// Each `<sup>` and `<sub>` that can be written; one that cannot stays (its
/// text is shown as it is: 1st, Mme, KDE®).
fn small_ones(html: &str) -> Option<String> {
    let mut out: Option<String> = None;
    for (name, small) in [
        ("sup", raised as fn(char) -> Option<char>),
        ("sub", lowered),
    ] {
        let html = out.as_deref().unwrap_or(html);
        let named = |tag: &[u8]| tag == name.as_bytes();
        let changed = replace_elements(
            html,
            named,
            |rest| rest.is_empty() || rest.starts_with(char::is_whitespace),
            |found| {
                // One in another ("x to the y squared").
                if found.inner.contains("<su") {
                    return None;
                }
                let text = decode_entities(&without_tags(found.inner));
                let text = text.trim();
                if text.is_empty() || text.len() > 24 {
                    return None;
                }
                let (start, end) = (found.whole.start, found.whole.end);
                if text.eq_ignore_ascii_case("tm") && name == "sup" {
                    return Some("™".into());
                }
                let before = letter_before(&html[..start]);
                let after_word = before.is_some_and(|c| c.is_alphanumeric() || ")]|".contains(c));
                if is_small(text, small) {
                    let has_digit = text.contains(|c: char| c.is_ascii_digit());
                    return (has_digit || after_word).then(|| in_text(found.inner, small));
                }
                let goes_on = letter_after(&html[end..]).is_some_and(char::is_alphanumeric);
                if !after_word || goes_on || !is_part_of_a_formula(text, &html[..start], name) {
                    return None;
                }
                let sign = if name == "sup" { '^' } else { '_' };
                Some(match is_simple(text) {
                    true => format!("{sign}{}", found.inner),
                    false => format!("{sign}({})", found.inner),
                })
            },
        );
        if let Cow::Owned(changed) = changed {
            out = Some(changed);
        }
    }
    out
}

fn without_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `html` with the text between its tags in small characters.
fn in_text(html: &str, small: fn(char) -> Option<char>) -> String {
    let mut out = String::with_capacity(html.len() * 2);
    let mut rest = html;
    while !rest.is_empty() {
        let (text, tail) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
        let text = decode_entities(text);
        out.extend(text.chars().map(|c| small(c).unwrap_or(c)));
        let tag = tail.find('>').map_or(tail.len(), |end| end + 1);
        out.push_str(&tail[..tag]);
        rest = &tail[tag..];
    }
    out
}

/// Whether all of a text has small characters ("2+", "-n", "1, 2"). A sign
/// alone does not need any (Disney+), and a word would be hard to read.
fn is_small(text: &str, small: fn(char) -> Option<char>) -> bool {
    let known = |c: char| small(c).is_some() || c == ',' || c == ' ';
    let letters = text.chars().filter(char::is_ascii_alphabetic).count();
    let others = text.chars().any(|c| !c.is_ascii_alphabetic() && c != ' ');
    let has_digit = text.contains(|c: char| c.is_ascii_digit());
    text.chars().all(known) && (has_digit || letters == 1 || letters > 0 && others)
}

/// Whether what stands small after a word belongs to a formula: the word is a
/// number or a name of one or two letters, and this is no ordinal ("1er") and
/// no title ("Mme").
fn is_part_of_a_formula(text: &str, before: &str, name: &str) -> bool {
    let formula = |c: char| c.is_ascii_alphanumeric() || "+-\u{2212}\u{2013}*/=.,() ".contains(c);
    if !text.chars().all(formula) {
        return false;
    }
    let (letters, digits) = word_before(before);
    let base = letters + digits <= 2 || letters == 0;
    let signs = text.contains(['+', '-', '\u{2212}', '\u{2013}', '*', '/', '=']);
    let one_letter = text.len() == 1 && !"aeordnts".contains(text);
    match name {
        "sup" => base && (signs || one_letter),
        // `d<sub>model</sub>`, `V<sub>TH</sub>`
        _ => base && !text.contains([' ', '(', ')']),
    }
}

/// How many letters and digits the word at the end of `html` has.
fn word_before(html: &str) -> (usize, usize) {
    let (mut letters, mut digits) = (0, 0);
    let mut in_tag = false;
    for c in html.chars().rev() {
        match c {
            '>' => in_tag = true,
            '<' if in_tag => in_tag = false,
            _ if in_tag => {}
            '0'..='9' => digits += 1,
            _ if c.is_alphanumeric() && letters < 20 => letters += 1,
            _ => break,
        }
    }
    (letters, digits)
}

/// One number or name, a sign before it at most.
fn is_simple(text: &str) -> bool {
    let rest = text.trim_start_matches(['-', '\u{2212}', '+']);
    text.chars().count() <= rest.chars().count() + 1
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_alphanumeric() || c == '.')
}

fn raised(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4'..='9' => char::from_u32('⁴' as u32 + (c as u32 - '4' as u32))?,
        '+' => '⁺',
        '-' | '\u{2212}' | '\u{2013}' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        _ => return None,
    })
}

fn lowered(c: char) -> Option<char> {
    const LETTERS: [(char, char); 17] = [
        ('a', 'ₐ'),
        ('e', 'ₑ'),
        ('h', 'ₕ'),
        ('i', 'ᵢ'),
        ('j', 'ⱼ'),
        ('k', 'ₖ'),
        ('l', 'ₗ'),
        ('m', 'ₘ'),
        ('n', 'ₙ'),
        ('o', 'ₒ'),
        ('p', 'ₚ'),
        ('r', 'ᵣ'),
        ('s', 'ₛ'),
        ('t', 'ₜ'),
        ('u', 'ᵤ'),
        ('v', 'ᵥ'),
        ('x', 'ₓ'),
    ];
    Some(match c {
        '0'..='9' => char::from_u32('₀' as u32 + (c as u32 - '0' as u32))?,
        '+' => '₊',
        '-' | '\u{2212}' | '\u{2013}' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        _ => LETTERS.iter().find(|(letter, _)| *letter == c)?.1,
    })
}

/// The digit or sign that a small character stands for, any other as it is.
pub(crate) fn full_size(c: char) -> char {
    let digits = "0123456789+-=()ni".chars();
    let mut same = digits.filter(|&d| raised(d) == Some(c));
    same.next().unwrap_or(c)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A part of a formula: its text, and whether it is an operator.
#[derive(Default)]
struct Part {
    text: String,
    operator: bool,
}

/// What a formula in MathML says, on one line: `<msup><mn>2</mn><mi>s</mi>
/// </msup>` is 2^s, a fraction a/b.
fn formula(xml: &str) -> String {
    let mut reader = Reader { xml, at: 0 };
    row(&reader.parts(0))
}

struct Reader<'h> {
    xml: &'h str,
    at: usize,
}

impl Reader<'_> {
    /// The elements up to the end of the one around them.
    fn parts(&mut self, depth: usize) -> Vec<Part> {
        let mut parts = Vec::new();
        while let Some(open) = self.xml[self.at..].find('<').map(|n| self.at + n) {
            let Some(close) = self.xml[open..].find('>').map(|n| open + n) else {
                break;
            };
            self.at = close + 1;
            let tag = &self.xml[open + 1..close];
            if tag.starts_with('/') {
                return parts;
            }
            if tag.ends_with('/') || tag.starts_with(['!', '?']) {
                continue;
            }
            let name = tag.split(|c: char| !c.is_ascii_alphanumeric()).next();
            // (Too deep: read as if these elements were side by side.)
            if depth < DEEPEST {
                parts.push(self.part(name.unwrap_or(""), depth + 1));
            }
        }
        self.at = self.xml.len();
        parts
    }

    fn part(&mut self, name: &str, depth: usize) -> Part {
        if matches!(name, "mi" | "mn" | "mo" | "mtext" | "ms") {
            let start = self.at;
            let length = self.xml[start..].find("</").unwrap_or(0);
            // The end of this element.
            self.at = start + length;
            self.parts(depth);
            let text = decode_entities(&without_tags(&self.xml[start..start + length]));
            // (Characters that only say how the parts belong together.)
            let text = text.replace(|c| ('\u{2061}'..='\u{2064}').contains(&c), "");
            return Part {
                text: text.trim().to_string(),
                operator: name == "mo",
            };
        }
        let parts = self.parts(depth);
        let nth = |n: usize| parts.get(n).map_or("", |part| part.text.as_str());
        let text = match name {
            "msup" | "mover" => small(nth(0), nth(1), '^'),
            "msub" | "munder" => small(nth(0), nth(1), '_'),
            "msubsup" | "munderover" => {
                let below = small(nth(0), nth(1), '_');
                format!("{below}{}", small("", nth(2), '^'))
            }
            "mfrac" => format!("{}/{}", in_brackets(nth(0)), in_brackets(nth(1))),
            "msqrt" => format!("√{}", in_brackets(&row(&parts))),
            "mroot" => {
                let of = small("", nth(1), '^');
                format!("{}√{}", of.trim_start_matches('^'), in_brackets(nth(0)))
            }
            "mtr" | "mfenced" | "mtable" => {
                let cells: Vec<&str> = parts.iter().map(|part| part.text.as_str()).collect();
                match name {
                    "mtr" => cells.join(" "),
                    "mtable" => cells.join("; "),
                    _ => format!("({})", cells.join(", ")),
                }
            }
            // Its first part is the formula, the others are notes for programs.
            "semantics" => nth(0).to_string(),
            "annotation" | "mphantom" => String::new(),
            _ => row(&parts),
        };
        Part {
            text,
            operator: false,
        }
    }
}

/// `base` with a small `text` after it.
fn small(base: &str, text: &str, sign: char) -> String {
    let (base, text) = (base.trim(), text.trim());
    // A line, an arrow or a tilde above a letter.
    if text.is_empty() || sign == '^' && "¯‾ˉ^ˆ~˜→⃗˙¨_".contains(text) {
        return base.to_string();
    }
    let base = match base.is_empty() || !base.contains(' ') {
        true => base.to_string(),
        false => in_brackets(base),
    };
    let characters = if sign == '^' { raised } else { lowered };
    let close: String = text.chars().filter(|c| *c != ' ').collect();
    if is_small(&close, characters) && !close.contains(',') {
        let text = close.chars().filter_map(characters);
        return base + &text.collect::<String>();
    }
    match is_simple(&close) || close.chars().count() == 1 {
        true => format!("{base}{sign}{close}"),
        false => format!("{base}{sign}({text})"),
    }
}

/// More than one name or number stands in brackets.
fn in_brackets(text: &str) -> String {
    let text = text.trim();
    let one = !text.contains([' ', '/', '+', '−']) || text.starts_with('(') && text.ends_with(')');
    match one {
        true => text.to_string(),
        false => format!("({text})"),
    }
}

/// Parts side by side, with spaces around what stands between two of them.
fn row(parts: &[Part]) -> String {
    let mut out = String::new();
    // Whether a value stands before: "a − b", but "= −b".
    let mut value = false;
    for part in parts.iter().filter(|part| !part.text.is_empty()) {
        let text = part.text.as_str();
        if !part.operator {
            // "log x", "sin θ"
            let word = |c: Option<char>| c.is_some_and(char::is_alphabetic);
            let named =
                |name: &str| name.chars().count() > 1 && name.chars().all(char::is_alphabetic);
            let last = out.rsplit(' ').next().unwrap_or("");
            if value && (named(last) || named(text) && word(out.chars().next_back())) {
                out.push(' ');
            }
            out.push_str(text);
            value = true;
        } else if matches!(
            text,
            "(" | "[" | "{" | "|" | "‖" | "!" | "%" | "′" | "∑" | "∏" | "∫"
        ) {
            out.push_str(text);
            value = value && matches!(text, "|" | "‖" | "!" | "%" | "′");
        } else if matches!(text, ")" | "]" | "}") {
            out.push_str(text);
            value = true;
        } else if matches!(text, "," | ";") {
            out.push_str(text);
            out.push(' ');
            value = false;
        } else if value {
            out.push(' ');
            out.push_str(text);
            out.push(' ');
            value = false;
        } else {
            out.push_str(text);
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::{formula, written};
    use crate::text::html_to_rich;

    #[test]
    fn powers_and_indexes() {
        for (html, text) in [
            // A power, a chemical formula, a price.
            ("10<sup>6</sup> times", "10⁶ times"),
            ("10<sup>-9</sup> m and 2<sup>32</sup>−1", "10⁻⁹ m and 2³²−1"),
            (
                "CO<sub>2</sub>, H<sub>2</sub>O, Ca<sup>2+</sup>",
                "CO₂, H₂O, Ca²⁺",
            ),
            ("tylko 9<sup>99</sup> zł", "tylko 9⁹⁹ zł"),
            // The number of a note, a link in it.
            ("a proton.<sup>1</sup> Try", "a proton.¹ Try"),
            ("shown<sup>1, 2</sup>", "shown¹, ²"),
            ("<sup>1</sup> A note", "¹ A note"),
            (
                "a proton.<sup><a href=\"https://a.example/x\">1</a></sup>",
                "a proton.[¹](https://a.example/x)",
            ),
            ("see[<sup>12</sup>]", "see[¹²]"),
            // What has no small characters.
            ("2<sup>N</sup> values", "2^N values"),
            ("2<sup>-k</sup>, 2<sup>N-1</sup>", "2^-k, 2^(N-1)"),
            ("<em>x</em><sup><em>k</em></sup>", "x^k"),
            (
                "d<sub>model</sub> and V<sub>TH</sub>",
                "d\\_model and V\\_TH",
            ),
            (
                "10<sup>n</sup>, q<sub>i</sub>, x<sub>n+1</sub>",
                "10ⁿ, qᵢ, xₙ₊₁",
            ),
            // Words, ordinals and signs as they were.
            (
                "the 1<sup>st</sup> and the 5<sup>th</sup>",
                "the 1st and the 5th",
            ),
            (
                "1<sup>er</sup>, 2<sup>e</sup>, M<sup>me</sup>",
                "1er, 2e, Mme",
            ),
            ("KDE<sup>®</sup>, Disney<sup>+</sup>", "KDE®, Disney+"),
            ("Tamagotchi<sup>TM</sup>", "Tamagotchi™"),
            ("a process<sup>[1]</sup>.", "a process[1]."),
            ("excu<sub>uuu</sub>use me", "excuuuuuse me"),
            (
                "<sub>Click/tap to play, file has audio</sub>",
                "Click/tap to play, file has audio",
            ),
            ("Smith<sup>a,b</sup>", "Smitha,b"),
            ("x<sup></sup>y", "xy"),
            ("x<sup>2", "x2"),
        ] {
            assert_eq!(html_to_rich(html), text, "{html}");
        }
        // Marks that lead around the page go as before.
        let note = "Rust<sup id=\"fnref1\"><a href=\"#fn1\">1</a></sup> is.";
        assert_eq!(html_to_rich(note), "Rust is.");
        // Bold lines stay headings.
        assert_eq!(
            html_to_rich("<p><b>10<sup>6</sup> reasons</b></p>"),
            "**10⁶ reasons**"
        );
    }

    #[test]
    fn formulas_on_one_line() {
        for (xml, text) in [
            ("<msup><mn>2</mn><mi>s</mi></msup>", "2^s"),
            (
                "<mfrac><msup><mn>2</mn><mi>s</mi></msup><mn>7</mn></mfrac>",
                "2^s/7",
            ),
            (
                "<mn>2454267027</mn><mo>−</mo><msup><mn>2</mn><mn>32</mn></msup>\
                 <mo>=</mo><mo>−</mo><mn>1840700269</mn>",
                "2454267027 − 2³² = −1840700269",
            ),
            (
                "<mi>f</mi><mo>(</mo><mi>x</mi><mo>,</mo><mi>y</mi><mo>)</mo><mo>&lt;</mo>\
                 <msqrt><mi>x</mi><mo>+</mo><mn>1</mn></msqrt>",
                "f(x, y) < √(x + 1)",
            ),
            (
                "<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi>\
                 </munderover><msub><mi>x</mi><mi>i</mi></msub>",
                "∑ᵢ₌₁ⁿ xᵢ",
            ),
            (
                "<semantics><mrow><mi>log</mi><mo>\u{2061}</mo><mi>x</mi></mrow>\
                 <annotation encoding=\"application/x-tex\">\\log x</annotation></semantics>",
                "log x",
            ),
            (
                "<mfrac><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mn>2</mn></mfrac>",
                "(a + b)/2",
            ),
            ("<mover accent=\"true\"><mi>x</mi><mo>¯</mo></mover>", "x"),
            ("<mroot><mi>x</mi><mn>3</mn></mroot>", "³√x"),
            ("<mi>x", ""),
            ("<msup>", ""),
        ] {
            assert_eq!(formula(xml), text, "{xml}");
        }
        let line = "by <math display=\"inline\"><mi>a</mi><mo>&lt;</mo><mi>b</mi></math> here";
        assert_eq!(html_to_rich(line), "by a < b here");
        // KaTeX draws each formula once more.
        let twice = "so <span class=\"katex\"><span class=\"katex-mathml\"><math><msup><mi>x</mi>\
                     <mn>2</mn></msup></math></span><span class=\"katex-html\" aria-hidden=\"true\">\
                     <span class=\"base\"><span>x</span>2</span></span></span>, <span>yes</span>";
        assert_eq!(html_to_rich(twice), "so x², yes");
        // One in another a hundred thousand times.
        let deep = format!("<math>{}<mi>x</mi>", "<mrow>".repeat(100_000));
        assert!(written(&(deep + "</math>")).len() < 10);
    }
}
