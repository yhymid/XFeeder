//! OPML for the dashboard: every channel's feeds as one file
//! (`/channels/opml`), and the feeds of a pasted OPML file added to a
//! channel (`/channels/import-opml`). OPML 2.0 (<http://opml.org/spec2.opml>):
//! an `outline` with `xmlUrl` is a feed; outlines may nest (folders).
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

/// Biggest OPML text read (a few thousand feeds).
pub const MAX_LEN: usize = 2 * 1024 * 1024;

fn attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The OPML of `channels` (name, feeds), one folder per channel.
pub fn export(channels: &[(String, Vec<String>)], created: &str) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n    <title>XFeeder feeds</title>\n",
    );
    out.push_str(&format!(
        "    <dateCreated>{}</dateCreated>\n  </head>\n  <body>\n",
        attr(created)
    ));
    for (name, feeds) in channels {
        out.push_str(&format!(
            "    <outline text=\"{0}\" title=\"{0}\">\n",
            attr(name)
        ));
        for feed in feeds {
            out.push_str(&format!(
                "      <outline type=\"rss\" text=\"{0}\" xmlUrl=\"{0}\"/>\n",
                attr(feed)
            ));
        }
        out.push_str("    </outline>\n");
    }
    out.push_str("  </body>\n</opml>\n");
    out
}

/// Every feed address (`xmlUrl`) of an OPML text, in order, without repeats.
pub fn feeds(text: &str) -> Result<Vec<String>, String> {
    if text.len() > MAX_LEN {
        return Err(format!(
            "The OPML text is too long (at most {} MB).",
            MAX_LEN / 1024 / 1024
        ));
    }
    let mut reader = Reader::from_str(text);
    let mut out: Vec<String> = Vec::new();
    let mut known = std::collections::HashSet::new();
    let mut opml = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => {
                let name = tag.local_name();
                if name.as_ref().eq_ignore_ascii_case(b"opml") {
                    opml = true;
                }
                if !name.as_ref().eq_ignore_ascii_case(b"outline") {
                    continue;
                }
                for a in tag.attributes().flatten() {
                    if !a.key.local_name().as_ref().eq_ignore_ascii_case(b"xmlurl") {
                        continue;
                    }
                    let value = a
                        .decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder())
                        .map_err(|e| format!("The OPML text is not valid XML ({e})."))?;
                    let url = value.trim();
                    if !url.is_empty() && known.insert(url.to_string()) {
                        out.push(url.to_string());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("The OPML text is not valid XML ({e}).")),
        }
    }
    if !opml {
        return Err("This is not an OPML file (no <opml> element).".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each address was compared with all before it: 2 MB took half a minute.
    #[test]
    fn a_long_list_is_read_in_no_time() {
        let one = |n: usize| format!("<outline xmlUrl=\"a.pl/{n}\"/>");
        let list: String = (0..60_000).map(one).collect();
        let text = format!("<opml>{list}{}</opml>", one(7));
        let started = std::time::Instant::now();
        assert_eq!(feeds(&text).unwrap().len(), 60_000);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn export_reads_back() {
        let channels = vec![
            (
                "Games & News".to_string(),
                vec![
                    "https://a.example/feed?x=1&y=2".to_string(),
                    "steampics://730".to_string(),
                ],
            ),
            ("Empty".to_string(), vec![]),
        ];
        let text = export(&channels, "Sat, 19 Dec 2026 00:00:00 GMT");
        assert!(text.contains("<outline text=\"Games &amp; News\" title=\"Games &amp; News\">"));
        assert!(text.contains("xmlUrl=\"https://a.example/feed?x=1&amp;y=2\""));
        assert_eq!(
            feeds(&text).unwrap(),
            ["https://a.example/feed?x=1&y=2", "steampics://730"]
        );
    }

    #[test]
    fn feeds_from_other_readers() {
        // Folders, a repeat, odd case, and outlines without a feed.
        let text = r#"<?xml version="1.0"?>
            <opml version="1.0"><head><title>Feedly</title></head><body>
              <outline text="Tech"><outline type="rss" text="A" xmlUrl=" https://a.example/rss "/>
                <outline text="note"/></outline>
              <outline TYPE="rss" text="B" XMLURL="https://b.example/atom.xml"></outline>
              <outline type="rss" text="A again" xmlUrl="https://a.example/rss"/>
            </body></opml>"#;
        assert_eq!(
            feeds(text).unwrap(),
            ["https://a.example/rss", "https://b.example/atom.xml"]
        );
        assert!(feeds("<rss><channel/></rss>").is_err());
        assert!(
            feeds("<opml><body><outline xmlUrl=\"https://a.example/?a&b\"/></body></opml>")
                .is_err()
        );
        assert!(feeds(&"x".repeat(MAX_LEN + 1)).is_err());
    }
}
