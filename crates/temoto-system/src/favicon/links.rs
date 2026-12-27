//! Where a website may have its icon.

use std::cmp::Reverse;

use url::Url;

/// More are not tried.
const MOST: usize = 8;
/// More are not even compared.
const MOST_LINKS: usize = 64;
const LONGEST: usize = 2048;
/// The usual sizes, for links that do not tell.
const TOUCH_SIDE: u32 = 180;
const SIDE: u32 = 32;

const TOUCH_FILE: &str = "/apple-touch-icon.png";
const FILE: &str = "/favicon.ico";

#[derive(Debug)]
pub struct Page {
    /// After the website sent us on.
    pub url: Url,
    pub html: String,
}

struct Link {
    url: Url,
    /// Made for the home screens of phones: large, and visible on any color.
    is_touch: bool,
    side: u32,
}

/// Where to look for the icon of the website at `asked`, best first.
pub fn places(asked: &Url, page: Option<&Page>) -> Vec<Url> {
    let at = page.map_or(asked, |page| &page.url);
    let mut links = page.map(links).unwrap_or_default();
    links.sort_by_key(|link| Reverse(link.side));
    let (touch, plain): (Vec<_>, Vec<_>) = links.into_iter().partition(|link| link.is_touch);
    let linked = |links: Vec<Link>| links.into_iter().map(|link| link.url);

    let mut places: Vec<Url> = Vec::new();
    // Rather than of the page where people log in, which may belong to somebody else.
    if site(at) != site(asked) {
        places.extend(asked.join(TOUCH_FILE));
        places.extend(asked.join(FILE));
    }
    places.extend(linked(touch));
    places.extend(at.join(TOUCH_FILE));
    places.extend(linked(plain));
    places.extend(at.join(FILE));

    let mut unique: Vec<Url> = Vec::new();
    for place in places {
        if unique.len() < MOST && !unique.contains(&place) {
            unique.push(place);
        }
    }
    unique
}

fn site(url: &Url) -> Option<&str> {
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host))
}

fn links(page: &Page) -> Vec<Link> {
    tags(&page.html)
        .iter()
        .filter_map(|tag| link(tag, &page.url))
        .take(MOST_LINKS)
        .collect()
}

fn link(tag: &Tag, page: &Url) -> Option<Link> {
    let get = |name: &str| {
        let mut attributes = tag.iter();
        attributes.find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(*value))
    };
    let kinds = get("rel")?.to_ascii_lowercase();
    let mut kinds = kinds.split_ascii_whitespace();
    let is_touch = kinds
        .clone()
        .any(|kind| kind.starts_with("apple-touch-icon"));
    if !is_touch && !kinds.any(|kind| kind == "icon") {
        return None;
    }
    let url = page.join(&get("href")?.replace("&amp;", "&")).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.as_str().len() > LONGEST {
        return None;
    }
    let ending = url.path().rsplit_once('.').map(|(_, ending)| ending);
    if ending == Some("svg") || get("type") == Some("image/svg+xml") {
        return None;
    }
    let side = match largest(get("sizes").unwrap_or_default()) {
        Some(side) => side,
        None if is_touch => TOUCH_SIDE,
        None => SIDE,
    };
    Some(Link {
        url,
        is_touch,
        side,
    })
}

/// Of sizes such as `16x16 32x32`.
fn largest(sizes: &str) -> Option<u32> {
    sizes
        .split_ascii_whitespace()
        .filter_map(|size| size.split(['x', 'X']).next()?.parse().ok())
        .max()
}

type Tag<'a> = Vec<(&'a str, &'a str)>;

/// The attributes of every `<link>`. Goes through the page once, whatever it holds.
fn tags(html: &str) -> Vec<Tag<'_>> {
    const LINK: &str = "<link";
    let lower = html.to_ascii_lowercase();
    let mut tags = Vec::new();
    let mut at = 0;
    while let Some(found) = lower[at..].find(LINK) {
        at += found + LINK.len();
        let rest = &html[at..];
        if rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '/') {
            let (tag, after) = attributes(rest);
            at = html.len() - after.len();
            tags.push(tag);
        }
    }
    tags
}

/// The attributes up to the end of the tag, and what comes after them.
fn attributes(mut rest: &str) -> (Tag<'_>, &str) {
    let is_space = |c: char| c.is_ascii_whitespace();
    let mut tag = Vec::new();
    loop {
        rest = rest.trim_start_matches(|c| is_space(c) || c == '/' || c == '=');
        if rest.is_empty() || rest.starts_with('>') {
            return (tag, rest);
        }
        let end = rest.find(|c| is_space(c) || "=>/".contains(c));
        let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
        let Some(value) = after.trim_start_matches(is_space).strip_prefix('=') else {
            tag.push((name, ""));
            rest = after;
            continue;
        };
        let value = value.trim_start_matches(is_space);
        let (value, after) = if let Some(quote @ ('"' | '\'')) = value.chars().next() {
            let value = &value[1..];
            value.split_once(quote).unwrap_or((value, ""))
        } else {
            let end = value.find(|c| is_space(c) || c == '>');
            value.split_at(end.unwrap_or(value.len()))
        };
        tag.push((name, value.trim()));
        rest = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn found(asked: &str, at: &str, html: &str) -> Vec<String> {
        let page = Page {
            url: url(at),
            html: html.to_owned(),
        };
        let places = places(&url(asked), Some(&page));
        places.iter().map(Url::to_string).collect()
    }

    #[test]
    fn large_icons_come_first() {
        let html = r#"<!doctype html><HEAD>
            <link rel="stylesheet" href="/icon.css"><linkrel="icon" href="/no.png">
            <LINK REL="Shortcut Icon" HREF=/16.png sizes=16x16>
            <link href='img/64.png?a=1&amp;b=2' rel='icon' sizes='32x32 64X64'/>
            <link rel="icon" type="image/svg+xml" href="/a"><link rel="icon" href="/a.svg">
            <link rel="icon" type="image/png" sizes="96x96" href="//cdn.example.com/a">
            <link rel=apple-touch-icon href="touch.png">
            <link rel="mask-icon" href="/mask.svg" color="red">
            <link rel="icon" href="data:image/png;base64,AAAA">"#;
        assert_eq!(
            found("https://example.com", "https://www.example.com/en/", html),
            [
                "https://www.example.com/en/touch.png",
                "https://www.example.com/apple-touch-icon.png",
                "https://cdn.example.com/a",
                "https://www.example.com/en/img/64.png?a=1&b=2",
                "https://www.example.com/16.png",
                "https://www.example.com/favicon.ico",
            ]
        );
    }

    #[test]
    fn the_icon_of_a_login_page_comes_last() {
        let html = r#"<link rel="icon" href="/login.png">"#;
        assert_eq!(
            found("https://mail.example.com", "https://login.net/a", html),
            [
                "https://mail.example.com/apple-touch-icon.png",
                "https://mail.example.com/favicon.ico",
                "https://login.net/apple-touch-icon.png",
                "https://login.net/login.png",
                "https://login.net/favicon.ico",
            ]
        );
    }

    #[test]
    fn a_website_without_a_page_may_still_have_an_icon() {
        let places = places(&url("http://router:8080"), None);
        let places: Vec<_> = places.iter().map(Url::as_str).collect();
        assert_eq!(
            places,
            [
                "http://router:8080/apple-touch-icon.png",
                "http://router:8080/favicon.ico"
            ]
        );
    }

    #[test]
    fn broken_pages_do_no_harm() {
        for html in [
            "<link",
            "<link ",
            "<link rel",
            "<link rel=",
            "<link rel=\"icon",
            "<link = = >",
            "<link rel=icon href=\"ü",
            "<link rel=icon href='http://['>",
            "<link rel=icon href=javascript:alert(1)>",
        ] {
            let at = "https://a.io/";
            assert!(found(at, at, html).len() <= 3, "{html}");
        }
        for many in ["<link rel=icon href=", "<link \"", "<link", "<link a='"] {
            tags(&many.repeat(100_000));
        }
        let many = (0..99).fold(String::new(), |many, n| {
            many + &format!("<link rel=icon href={n}>")
        });
        let at = "https://a.io/";
        assert_eq!(found(at, at, &many).len(), MOST);
        let far = format!("https://a.io/{}/", "a".repeat(LONGEST));
        let usual = [
            "https://a.io/apple-touch-icon.png",
            "https://a.io/favicon.ico",
        ];
        assert_eq!(found(at, &far, &many), usual);
    }
}
