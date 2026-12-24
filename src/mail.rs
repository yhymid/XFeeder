//! Mails on the pages of a mailing list's archive that MHonArc made
//! (seclists.org and most of the older ones): the page says where the mail
//! begins and ends. What a program added to it is left out: the signature of
//! PGP and the line of the list, which every mail has.
use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

pub fn of_archive(html: &str) -> Option<String> {
    static PRE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<pre(?-u:\b)[^<>]*>").expect("static"));
    let (_, rest) = html.split_once("<!--X-Body-of-Message-->")?;
    let (text, _) = rest.split_once("<!--X-Body-of-Message-End-->")?;
    let text = without_footers(text);
    let text = without_signature(&text);
    if crate::text::strip_html(&text).trim().is_empty() {
        return None;
    }
    // These are no code: they have the lines as they were typed.
    let text = PRE.replace_all(&text, "<pre style=\"white-space:pre-wrap\">");
    Some(text.into_owned())
}

/// A row of underscores and "Sent through the … mailing list" with its
/// addresses, also those in the mails that this one quotes.
fn without_footers(text: &str) -> Cow<'_, str> {
    static FOOTER: LazyLock<Regex> = LazyLock::new(|| {
        // The row and the lines after it, up to an empty one.
        let link = r"<a(?-u:\b)[^<>]*>[^<>]*</a>";
        let line = format!(r"(?:[^\r\n<_]|{link})(?:[^\r\n<]|{link})*");
        Regex::new(&format!(
            r"(?m)(^|>)_{{40,}}[ \t]*\r?\n((?:{line}(?:\r?\n|\z)?){{1,5}})"
        ))
        .expect("static")
    });
    FOOTER.replace_all(text, |found: &regex::Captures| {
        let footer = found[2].contains("mailing list");
        found[if footer { 1 } else { 0 }].to_owned()
    })
}

fn without_signature(text: &str) -> Cow<'_, str> {
    static ARMOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?s)-----BEGIN PGP SIGNED MESSAGE-----\r?\n(?:[A-Z][\w-]*: [^\n]*\n)*|-----BEGIN PGP (?:SIGNATURE|PUBLIC KEY BLOCK)-----.*?-----END PGP (?:SIGNATURE|PUBLIC KEY BLOCK)-----",
        )
        .expect("static")
    });
    if !text.contains("-----BEGIN PGP ") {
        return Cow::Borrowed(text);
    }
    // A signed text has "- " before a line that begins with a dash.
    ARMOR.replace_all(text, "").replace("\n- -", "\n-").into()
}

#[cfg(test)]
mod tests {
    use crate::full_text::extract;

    /// A page of seclists.org (23.12.2026), shortened.
    fn page(mail: &str) -> String {
        format!(
            "<html><body><main><h1 class=\"m-title\">Re: CVE request</h1>\
             <!--X-Head-of-Message--><em>From</em>: P<br><!--X-Body-of-Message-->\n{mail}\n\
             <!--X-Body-of-Message-End--><!--X-MsgBody-End-->\
             <h3 class=\"m-thread\">Current thread:</h3><ul class=\"thread\"><li>\
             <a href=\"1276\">CVE request</a> <em>P (Dec 22)</em></li></ul></main></body></html>"
        )
    }

    fn text(mail: &str) -> String {
        let article = extract(&page(mail), "https://seclists.org/oss-sec/2026/q4/1298");
        crate::parsers::rich(&article.unwrap())
    }

    const PRE: &str = "<pre style=\"margin: 0em;\">";

    #[test]
    fn a_mail_and_the_one_that_it_answers() {
        let mail = format!(
            "{PRE}On Wed, Dec 23, 2026 at 02:18:36PM +0100, Florian wrote:\n</pre>\
             <blockquote style=\"border-left: #5555EE solid 0.2em\">{PRE}These requests should now use the web form, as this quoted line says in a much wider window than the answer below\nit does.\n</pre></blockquote>\
             {PRE}\n\nThank you, see &lt;<a rel=\"nofollow\" href=\"https://a.example/x\">https://a.example/x</a>&gt;. I was not\naware of this change, nor were the others on the list who wrote\nabout it in the last weeks.\n\nOnly this version has it, which is the one that everybody\ncan install.\n\nThe library will have the correction in its next version (2.0).\nLimits are for those who cannot update.\n\n- one\n- two\n\nCheers,\nPeter\n\n</pre>"
        );
        assert_eq!(
            text(&mail),
            "On Wed, Dec 23, 2026 at 02:18:36PM +0100, Florian wrote:\n\
             > These requests should now use the web form, as this quoted line says in a much wider window than the answer below it does.\n\
             Thank you, see <https://a.example/x>. I was not aware of this change, nor were the others on the list who wrote about it in the last weeks.\n\
             Only this version has it, which is the one that everybody can install.\n\
             The library will have the correction in its next version (2.0). Limits are for those who cannot update.\n\
             - one\n- two\nCheers,\nPeter"
        );
        assert_eq!(text(&format!("{PRE}+1\n</pre>")), "+1");
        assert!(super::of_archive(&page("<pre>\n</pre>")).is_none());
    }

    #[test]
    fn what_a_program_added() {
        let mail = format!(
            "{PRE}-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\nAPPLE-SA-12-21-2026-9 tvOS 27.3.1\n\n- -- \nProduct Security\n\n-----BEGIN PGP SIGNATURE-----\n\niQIzBAEBCAAdFiEEhjkl+zMLNwFiCT1o4Ifiq8DH7PUFAmspoeYACgkQ4Ifiq8DH\n=sk+u\n-----END PGP SIGNATURE-----</pre>{PRE}_______________________________________________\nSent through the Full Disclosure mailing list\n<a  rel=\"nofollow\" href=\"https://nmap.org/mailman/listinfo/fulldisclosure\">https://nmap.org/mailman/listinfo/fulldisclosure</a>\nWeb Archives &amp; RSS: <a  rel=\"nofollow\" href=\"https://seclists.org/fulldisclosure/\">https://seclists.org/fulldisclosure/</a></pre>"
        );
        let text = text(&mail);
        assert!(
            text.starts_with("APPLE-SA-12-21-2026-9 tvOS 27.3.1"),
            "{text}"
        );
        for part in ["PGP", "iQIz", "___", "Sent through", "listinfo", "- -"] {
            assert!(!text.contains(part), "{part}: {text}");
        }
        // Underscores of the mail itself, and what is after the list's line.
        let row = "_".repeat(47);
        let own = format!("Name:\n{row}\nPlace:\n\n{row}\nThe mailing list\n\nMore");
        assert_eq!(
            super::without_footers(&own),
            format!("Name:\n{row}\nPlace:\n\n\nMore")
        );
    }
}
