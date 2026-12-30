//! Presses keys and moves the pointer to try a desktop, as told on standard input: `text Grüezi`,
//! `keys 29 20` for Ctrl + T, `move 100 0`, `scroll 0 50`, `zoom 1`, or `click left`. The first
//! argument is the token of the last time, if any.

use std::io::BufRead as _;

use anyhow::Context as _;
use temoto_system::keys::{Button, Devices, Session};
use zbus::Connection;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let token = std::env::args().nth(1);
    let bus = Connection::session().await?;
    let devices = Devices::KeyboardAndPointer;
    let Some((session, token)) = Session::open(&bus, devices, token.as_deref()).await? else {
        println!("not allowed");
        return Ok(());
    };
    println!("allowed {}", token.unwrap_or_default());
    for line in std::io::stdin().lock().lines() {
        match line?.split_once(' ') {
            Some(("text", text)) => session.type_text(text).await?,
            Some(("keys", keys)) => {
                let keys: Vec<u16> = keys.split(' ').map(str::parse).collect::<Result<_, _>>()?;
                session.press(&keys).await?;
            }
            Some(("move", by)) => {
                let (x, y) = pair(by)?;
                session.move_by(x, y).await?;
            }
            Some(("scroll", by)) => {
                let (x, y) = pair(by)?;
                session.scroll(x, y).await?;
            }
            Some(("zoom", steps)) => session.zoom(steps.parse()?).await?,
            Some(("click", button)) => {
                let button = match button {
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => Button::Left,
                };
                session.button(button, true).await?;
                session.button(button, false).await?;
            }
            _ => println!("text, keys, move, scroll, zoom or click?"),
        }
    }
    session.close().await;
    Ok(())
}

fn pair(text: &str) -> anyhow::Result<(f64, f64)> {
    let (x, y) = text.split_once(' ').context("two numbers")?;
    Ok((x.parse()?, y.parse()?))
}
