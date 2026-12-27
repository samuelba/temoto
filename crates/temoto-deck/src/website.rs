//! The addresses of websites, as people type them.

/// An address that a browser can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Website {
    /// Always starts with `http://` or `https://`.
    pub url: String,
    /// Where it is, without a leading `www.`.
    pub host: String,
    /// The address of the whole site: nothing of the page, and no password.
    pub origin: String,
}

impl Website {
    /// Reads an address with or without its `https://`. The finer rules are left to the browser.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return None;
        }
        let (scheme, rest) = match text.split_once("://") {
            Some((scheme, rest)) if is_scheme(scheme) => (Some(scheme.to_lowercase()), rest),
            _ => (None, text),
        };
        if !matches!(scheme.as_deref(), None | Some("http" | "https")) {
            return None;
        }
        let place = rest.split(['/', '\\', '?', '#']).next()?;
        let server = match place.rsplit_once('@') {
            // Rather a mail address.
            Some(_) if scheme.is_none() => return None,
            Some((_, server)) => server,
            None => place,
        };
        let host = without_port(server)?.to_lowercase();
        if !host.starts_with(|c: char| c.is_alphanumeric() || c == '[') {
            return None;
        }
        let scheme = scheme.unwrap_or_else(|| "https".to_owned());
        Some(Self {
            url: format!("{scheme}://{rest}"),
            host: host.strip_prefix("www.").unwrap_or(&host).to_owned(),
            origin: format!("{scheme}://{}", server.to_lowercase()),
        })
    }
}

fn is_scheme(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
}

/// Nothing if the port is not a number.
fn without_port(host: &str) -> Option<&str> {
    match host.rsplit_once(':') {
        // The colons of an IPv6 address are in brackets.
        Some((_, port)) if port.ends_with(']') => Some(host),
        Some((host, port)) => port.parse::<u16>().is_ok().then_some(host),
        None => Some(host),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_as_people_type_them() {
        for (text, url, host, origin) in [
            (
                "example.com",
                "https://example.com",
                "example.com",
                "https://example.com",
            ),
            (
                " www.example.com/a?b#c ",
                "https://www.example.com/a?b#c",
                "example.com",
                "https://www.example.com",
            ),
            (
                "HTTP://Example.com",
                "http://Example.com",
                "example.com",
                "http://example.com",
            ),
            (
                "localhost:8123/x",
                "https://localhost:8123/x",
                "localhost",
                "https://localhost:8123",
            ),
            (
                "http://me:pw@router",
                "http://me:pw@router",
                "router",
                "http://router",
            ),
            (
                "http://[::1]:80/",
                "http://[::1]:80/",
                "[::1]",
                "http://[::1]:80",
            ),
            ("https://[::1]", "https://[::1]", "[::1]", "https://[::1]"),
            ("a.io\\b", "https://a.io\\b", "a.io", "https://a.io"),
            (
                "zürich.ch/@tram",
                "https://zürich.ch/@tram",
                "zürich.ch",
                "https://zürich.ch",
            ),
            (
                "a.io/?to=http://b.io",
                "https://a.io/?to=http://b.io",
                "a.io",
                "https://a.io",
            ),
        ] {
            let expected = Website {
                url: url.to_owned(),
                host: host.to_owned(),
                origin: origin.to_owned(),
            };
            assert_eq!(Website::read(text), Some(expected), "{text}");
        }
    }

    #[test]
    fn nothing_but_websites_is_opened() {
        for text in [
            "",
            "https://",
            "https:///etc/passwd",
            "/etc/passwd",
            "file:///etc/passwd",
            "ftp://example.com",
            "javascript:alert(1)",
            "me@example.com",
            "mailto:me@example.com",
            "two words.com",
            "example.com\n--help",
            "example.com:port",
            "--help",
            "https://-x",
        ] {
            assert_eq!(Website::read(text), None, "{text:?}");
        }
    }
}
