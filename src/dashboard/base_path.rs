//! The dashboard below a path of another site
//! (`XFEEDER_DASHBOARD_BASE_PATH=/xfeeder/dashboard`):
//! `https://example.com/xfeeder/dashboard/`.
//!
//! The pages know nothing of it. A request loses the path when it comes in, and
//! an answer gets it when it goes out: the links and forms of a page, a
//! redirect, the cookies (the rest of the site is not sent them) and what a
//! phone keeps for its home screen. A request without the path is answered as
//! well: some proxies take it off themselves (`proxy_pass http://…:3000/;`),
//! and somebody who comes through an SSH tunnel has none.
use axum::body::{Body, to_bytes};
use axum::http::{HeaderValue, header};
use axum::response::Response;

/// Empty, or "/xfeeder/dashboard": from a slash on, without one at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct BasePath(String);

impl BasePath {
    pub(super) fn new(text: &str) -> Result<Self, String> {
        let path = text.trim().trim_matches('/');
        if path.is_empty() {
            return Ok(Self::default());
        }
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._~".contains(c);
        let part = |part: &str| !matches!(part, "" | "." | "..") && part.chars().all(plain);
        match path.split('/').all(part) {
            true => Ok(Self(format!("/{path}"))),
            false => Err(
                "XFEEDER_DASHBOARD_BASE_PATH must be a path like /xfeeder/dashboard: letters, digits and -._~ between slashes."
                    .into(),
            ),
        }
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// The address of a page as the pages know it.
    pub(super) fn inside<'a>(&self, path: &'a str) -> &'a str {
        match path.strip_prefix(self.0.as_str()) {
            Some("") => "/",
            Some(rest) if rest.starts_with('/') => rest,
            _ => path,
        }
    }

    pub(super) async fn outside(&self, mut response: Response) -> Response {
        if self.0.is_empty() {
            return response;
        }
        let headers = response.headers_mut();
        if let Some(to) = headers
            .get(header::LOCATION)
            .and_then(|to| to.to_str().ok())
            && let Ok(to) = HeaderValue::from_str(&self.address(to))
        {
            headers.insert(header::LOCATION, to);
        }
        let cookies: Vec<HeaderValue> = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|cookie| {
                let parts = cookie.to_str().ok()?.split("; ").map(|part| match part {
                    "Path=/" => format!("Path={}", self.0),
                    part => part.to_string(),
                });
                HeaderValue::from_str(&parts.collect::<Vec<_>>().join("; ")).ok()
            })
            .collect();
        headers.remove(header::SET_COOKIE);
        for cookie in cookies {
            headers.append(header::SET_COOKIE, cookie);
        }
        let kind = headers
            .get(header::CONTENT_TYPE)
            .and_then(|kind| kind.to_str().ok())
            .unwrap_or("");
        let names: &[&str] = if kind.starts_with("text/html") {
            &["href=\"", "action=\"", "src=\""]
        } else if kind.starts_with("application/manifest+json") {
            &["\"start_url\":\"", "\"src\":\""]
        } else {
            return response;
        };
        let (parts, body) = response.into_parts();
        // (All of it was made here and stands in the memory already.)
        let bytes = to_bytes(body, usize::MAX).await.unwrap_or_default();
        let page = String::from_utf8_lossy(&bytes);
        Response::from_parts(parts, Body::from(self.page(&page, names)))
    }

    /// An address of this dashboard with the path before it.
    fn address(&self, to: &str) -> String {
        match to.starts_with('/') && !to.starts_with("//") {
            true => format!("{}{to}", self.0),
            false => to.to_string(),
        }
    }

    /// A page whose addresses have the path before them. What somebody wrote
    /// himself cannot look like one: its quotes are `&quot;` there.
    fn page(&self, page: &str, names: &[&str]) -> String {
        let mut out = String::with_capacity(page.len() + page.len() / 8);
        let mut rest = page;
        while let Some(at) = rest.find("\"/") {
            let (before, from) = rest.split_at(at + 1);
            out.push_str(before);
            if names.iter().any(|name| before.ends_with(name)) && !from.starts_with("//") {
                out.push_str(&self.0);
            }
            rest = from;
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_read_with_and_without_its_slashes() {
        for text in [
            "/xfeeder/dashboard",
            "xfeeder/dashboard/",
            " /xfeeder/dashboard/ ",
        ] {
            assert_eq!(BasePath::new(text).unwrap().as_str(), "/xfeeder/dashboard");
        }
        for text in ["", " ", "/"] {
            assert_eq!(BasePath::new(text), Ok(BasePath::default()));
        }
        for text in [
            "/a b",
            "/a//b",
            "/../a",
            "/a/.",
            "/a?b",
            "/a\"b",
            "https://a.pl/x",
            "/ż",
        ] {
            assert!(BasePath::new(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_request_loses_the_path() {
        let base = BasePath::new("/xfeeder/dashboard").unwrap();
        for (path, inside) in [
            ("/xfeeder/dashboard", "/"),
            ("/xfeeder/dashboard/", "/"),
            ("/xfeeder/dashboard/dev/logs", "/dev/logs"),
            // A proxy that took it off, an SSH tunnel.
            ("/", "/"),
            ("/channels", "/channels"),
            ("/xfeeder/dashboards", "/xfeeder/dashboards"),
        ] {
            assert_eq!(base.inside(path), inside);
        }
        let none = BasePath::default();
        assert_eq!(none.inside("/channels"), "/channels");
        assert_eq!(none.inside("/"), "/");
    }

    #[tokio::test]
    async fn an_answer_gets_the_path() {
        let answer = |kind: &str, body: &str| {
            Response::builder()
                .header(header::CONTENT_TYPE, kind)
                .header(header::LOCATION, "/channels?ok=Saved")
                .header(header::SET_COOKIE, "a=1; Path=/; HttpOnly")
                .header(header::SET_COOKIE, "b=/; Max-Age=5; Path=/")
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        let base = BasePath::new("/x/y").unwrap();
        let html = "<a href=\"/\">1</a><form method=\"post\" action=\"/add\"><a href=\"//b.pl/\">2</a>\
                    <a href=\"https://c.pl/\">3</a><input value=\"/c?key=1\">href=&quot;/no&quot;<a href=\"#c0\">";
        let sent = base.outside(answer("text/html; charset=utf-8", html)).await;
        assert_eq!(sent.headers()[header::LOCATION], "/x/y/channels?ok=Saved");
        let cookies: Vec<_> = sent.headers().get_all(header::SET_COOKIE).iter().collect();
        assert_eq!(
            cookies,
            ["a=1; Path=/x/y; HttpOnly", "b=/; Max-Age=5; Path=/x/y"]
        );
        let text = |sent: Response| async {
            let bytes = to_bytes(sent.into_body(), usize::MAX).await.unwrap();
            String::from_utf8(bytes.to_vec()).unwrap()
        };
        assert_eq!(
            text(sent).await,
            "<a href=\"/x/y/\">1</a><form method=\"post\" action=\"/x/y/add\"><a href=\"//b.pl/\">2</a>\
             <a href=\"https://c.pl/\">3</a><input value=\"/c?key=1\">href=&quot;/no&quot;<a href=\"#c0\">"
        );
        let json = "{\"start_url\":\"/\",\"icons\":[{\"src\":\"/favicon.svg\"}]}";
        let sent = base
            .outside(answer("application/manifest+json", json))
            .await;
        assert_eq!(
            text(sent).await,
            "{\"start_url\":\"/x/y/\",\"icons\":[{\"src\":\"/x/y/favicon.svg\"}]}"
        );
        // Others, and all without a path of its own, stay as they are.
        let sent = base.outside(answer("text/css", "a:is([href=\"/\"])")).await;
        assert_eq!(text(sent).await, "a:is([href=\"/\"])");
        let sent = BasePath::default().outside(answer("text/html", html)).await;
        assert_eq!(sent.headers()[header::LOCATION], "/channels?ok=Saved");
        assert_eq!(text(sent).await, html);
    }
}
