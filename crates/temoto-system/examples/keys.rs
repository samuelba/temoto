//! Presses keys to try a desktop, as told on standard input: `text Grüezi`, or `keys 29 20` for
//! Ctrl + T. The first argument is the token of the last time, if any.

use std::io::BufRead as _;

use temoto_system::keys::Session;
use zbus::Connection;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let token = std::env::args().nth(1);
    let bus = Connection::session().await?;
    let Some((session, token)) = Session::open(&bus, token.as_deref()).await? else {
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
            _ => println!("text or keys?"),
        }
    }
    session.close().await;
    Ok(())
}
