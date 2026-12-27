//! The icons of websites, fetched from the websites themselves.

mod links;
mod reach;

use std::io::Read as _;
use std::time::{Duration, Instant};

use image::RgbaImage;
use tokio::sync::Semaphore;
use ureq::unversioned::transport::DefaultConnector;
use ureq::{Agent, Error, ResponseExt as _};
use url::Url;

use crate::icons::{IconError, SIDE};
use crate::picture;
use links::Page;
use reach::Reach;

const FETCHED_WITHIN: Duration = Duration::from_secs(8);
/// For all requests to a website. The last one may take longer.
const FOUND_WITHIN: Duration = Duration::from_secs(20);
const REDIRECTS: u32 = 5;
/// Links to icons are at the start of a page.
const MAX_PAGE: u64 = 1024 * 1024;
const MAX_ICON: u64 = 1024 * 1024;
/// Smaller ones are not worth showing.
const MIN_SIDE: u32 = 16;
/// Some websites turn away what does not look like a browser.
const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; temoto/",
    env!("CARGO_PKG_VERSION"),
    ")"
);

/// What was begun cannot be stopped.
static LOADING: Semaphore = Semaphore::const_new(2);

#[derive(Debug, thiserror::Error)]
pub enum FaviconError {
    #[error("not the address of a website: {0}")]
    Address(#[from] url::ParseError),
    #[error("cannot open the website: {0}")]
    Fetch(#[from] Box<ureq::Error>),
    #[error("the website has no icon that can be shown")]
    Missing,
    #[error("loading the icon was interrupted")]
    Interrupted,
}

/// Loads the icon of the website at `origin`, such as `https://example.com`, as a PNG file. Only
/// asks for its first page, as opening others could do something.
pub async fn load(origin: String) -> Result<Vec<u8>, FaviconError> {
    let turn = LOADING
        .acquire()
        .await
        .map_err(|_| FaviconError::Interrupted)?;
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        find(&Url::parse(&origin)?)
    })
    .await
    .map_err(|_| FaviconError::Interrupted)?
}

fn find(origin: &Url) -> Result<Vec<u8>, FaviconError> {
    let until = Instant::now() + FOUND_WITHIN;
    let config = Agent::config_builder()
        .https_only(origin.scheme() == "https")
        .max_redirects(REDIRECTS)
        .timeout_global(Some(FETCHED_WITHIN))
        .user_agent(USER_AGENT)
        .build();
    let agent = Agent::with_parts(config, DefaultConnector::default(), Reach::default());
    let page = match open(&agent, origin) {
        Ok(page) => Some(page),
        Err(error) if is_away(&error) => return Err(Box::new(error).into()),
        // Its icon may still be where it usually is.
        Err(_) => None,
    };
    links::places(origin, page.as_ref())
        .iter()
        .take_while(|_| Instant::now() < until)
        .find_map(|place| {
            let icon = fetch(&agent, place)
                .inspect_err(|error| tracing::debug!(%error, "no icon there"))
                .ok()?;
            draw(&icon)
                .inspect_err(|error| tracing::debug!(%error, "not an icon"))
                .ok()
        })
        .ok_or(FaviconError::Missing)
}

/// Whether the website cannot be reached at all.
fn is_away(error: &Error) -> bool {
    matches!(
        error,
        Error::Io(_) | Error::Timeout(_) | Error::HostNotFound | Error::ConnectionFailed
    )
}

fn open(agent: &Agent, origin: &Url) -> Result<Page, Error> {
    let response = agent.get(origin.as_str()).call()?;
    let url = Url::parse(&response.get_uri().to_string()).unwrap_or_else(|_| origin.clone());
    let mut html = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_PAGE)
        .read_to_end(&mut html)?;
    Ok(Page {
        url,
        html: String::from_utf8_lossy(&html).into_owned(),
    })
}

fn fetch(agent: &Agent, icon: &Url) -> Result<Vec<u8>, Error> {
    let mut response = agent.get(icon.as_str()).call()?;
    let body = response.body_mut().with_config();
    body.limit(MAX_ICON).read_to_vec()
}

/// Leaves out SVG, as drawing one that means harm can take all memory or never end.
fn draw(icon: &[u8]) -> Result<Vec<u8>, IconError> {
    let picture = picture::open(icon, SIDE)?;
    if picture.width().max(picture.height()) < MIN_SIDE {
        return Err(IconError::Missing);
    }
    Ok(picture::png(&rounded(picture))?)
}

/// Icons that fill their square get round corners, as phones and browsers draw them.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "icons are small, and alpha stays between 0 and 255"
)]
fn rounded(mut picture: RgbaImage) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let corners = [
        (0, 0),
        (width - 1, 0),
        (0, height - 1),
        (width - 1, height - 1),
    ];
    if corners
        .iter()
        .any(|(x, y)| picture.get_pixel(*x, *y).0[3] <= u8::MAX / 2)
    {
        return picture;
    }
    let radius = width.min(height) as f32 * 0.2;
    // How far a pixel is beyond where the corner begins to turn.
    let beyond = |at: u32, side: u32| {
        let middle = at as f32 + 0.5;
        (radius - middle)
            .max(middle - (side as f32 - radius))
            .max(0.0)
    };
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let distance = beyond(x, width).hypot(beyond(y, height));
        let covered = (radius - distance + 0.5).clamp(0.0, 1.0);
        pixel.0[3] = (f32::from(pixel.0[3]) * covered).round() as u8;
    }
    picture
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Cursor, Write as _};
    use std::net::TcpListener;

    use image::{ImageFormat, Rgba};

    use super::*;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);

    fn square(side: u32, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        let picture = RgbaImage::from_pixel(side, side, RED);
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn pixels(png: &[u8]) -> RgbaImage {
        image::load_from_memory(png).unwrap().into_rgba8()
    }

    /// A website on this computer. Answers with a file, or sends on to a path.
    fn website(
        answer: impl Fn(&str) -> Option<Result<Vec<u8>, String>> + Send + 'static,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let Some(asked) = lines.next() else { continue };
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let path = asked.split(' ').nth(1).unwrap();
                let (head, body) = match answer(path) {
                    Some(Ok(body)) => ("200 OK".to_owned(), body),
                    Some(Err(to)) => (format!("302 Found\r\nLocation: {to}"), Vec::new()),
                    None => ("404 Not Found".to_owned(), Vec::new()),
                };
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 {head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(&[head.as_bytes(), &body].concat());
            }
        });
        origin
    }

    #[tokio::test]
    async fn the_best_icon_that_works_is_taken() {
        let origin = website(|path| match path {
            "/" => Some(Err("/start/".to_owned())),
            "/start/" => Some(Ok(br#"<link rel="icon" sizes="99x99" href="broken.png">
                <link rel="icon" sizes="64x64" href="good.png">"#
                .to_vec())),
            "/start/broken.png" => Some(Ok(b"nonsense".to_vec())),
            "/start/good.png" => Some(Ok(square(64, ImageFormat::Png))),
            "/favicon.ico" => Some(Ok(square(32, ImageFormat::Ico))),
            _ => None,
        });
        assert_eq!(pixels(&load(origin).await.unwrap()).width(), 64);
    }

    #[tokio::test]
    async fn a_website_that_refuses_its_page_can_still_have_an_icon() {
        let origin =
            website(|path| (path == "/favicon.ico").then(|| Ok(square(32, ImageFormat::Ico))));
        assert_eq!(pixels(&load(origin).await.unwrap()).width(), 32);
        let missing = load(website(|_| None)).await;
        assert!(matches!(missing, Err(FaviconError::Missing)));
        let missing = load(website(|_| Some(Ok(b"<html>".to_vec())))).await;
        assert!(matches!(missing, Err(FaviconError::Missing)));
        let turning = website(|path| match path {
            "/" => Some(Err("/".to_owned())),
            "/favicon.ico" => Some(Ok(square(32, ImageFormat::Ico))),
            _ => None,
        });
        assert_eq!(pixels(&load(turning).await.unwrap()).width(), 32);
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let gone = load(format!("http://{}", nobody.unwrap())).await;
        assert!(matches!(gone, Err(FaviconError::Fetch(_))));
        let nonsense = load("nonsense".to_owned()).await;
        assert!(matches!(nonsense, Err(FaviconError::Address(_))));
    }

    #[test]
    fn full_squares_get_round_corners() {
        for (side, drawn) in [(300, SIDE), (32, 32)] {
            let icon = pixels(&draw(&square(side, ImageFormat::Png)).unwrap());
            assert_eq!(icon.dimensions(), (drawn, drawn));
            assert_eq!(icon.get_pixel(0, 0).0[3], 0);
            assert_eq!(*icon.get_pixel(drawn / 2, 0), RED);
            assert_eq!(*icon.get_pixel(drawn / 2, drawn / 2), RED);
        }
        let mut dot = RgbaImage::new(32, 32);
        dot.put_pixel(1, 1, RED);
        let dot = pixels(&draw(&picture::png(&dot).unwrap()).unwrap());
        assert_eq!(*dot.get_pixel(1, 1), RED, "it stays as it is");
        assert!(
            draw(br#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>"#).is_err()
        );
        assert!(draw(&square(MIN_SIDE - 1, ImageFormat::Png)).is_err());
    }
}
