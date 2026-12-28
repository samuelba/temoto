//! The command line. Without a command, Temoto opens its editor.

mod pressing;

use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::time::Duration;

use anyhow::{Context as _, bail};
use clap::{Parser, Subcommand};
use futures_util::StreamExt as _;
use qrcode::QrCode;
use qrcode::render::unicode::Dense1x2;
use temoto_link::hub::usb_phones;
use zbus::Connection;

use crate::desktop::ipc::{Client, ClientError};
use crate::desktop::{autostart, launch, usb_rule};
use crate::editor;
use crate::service;
use crate::service::request::{Status, Way};
use crate::storage::UsbDevice;

const STOPS_WITHIN: Duration = Duration::from_secs(10);
const LAST_WORK: Duration = Duration::from_secs(1);

/// Turns an Android phone into a control deck for this computer.
#[derive(Debug, Parser)]
#[command(name = "temoto", version)]
pub struct Arguments {
    /// Open the editor ready to pair a phone.
    #[arg(long)]
    pair: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Serve phones in the background.
    Serve,
    /// Show the paired phones and those on USB.
    Status,
    /// Do what a tap on a component does.
    Press {
        /// The label or the ID of the component.
        #[arg(required_unless_present = "list")]
        component: Option<String>,
        /// Show what can be pressed.
        #[arg(long, conflicts_with = "component")]
        list: bool,
    },
    /// Turn the connected phones to a page.
    Page {
        /// The name of the page, or such as "Page 2" if it has none.
        name: String,
        /// Only the phone with this name.
        #[arg(long)]
        phone: Option<String>,
    },
    /// Pair a phone from this terminal.
    Pair,
    /// Use a phone over USB, or stop doing so.
    Usb {
        /// The serial number, as `temoto status` shows it.
        serial: String,
        #[arg(long)]
        off: bool,
    },
    /// Let your user use the chosen phones over USB. Asks for the administrator's password.
    UsbSetup {
        /// Only show the rule.
        #[arg(long)]
        show: bool,
    },
    /// Start with the desktop session, or not.
    Autostart {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Install the latest release, if `install.sh` installed Temoto.
    SelfUpdate,
    /// Stop the background service.
    Quit,
    /// Start the background service, or start it anew if it runs.
    Restart {
        /// Do nothing when it does not run.
        #[arg(long)]
        if_running: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Switch {
    On,
    Off,
}

/// Must run on the main thread, outside of any async runtime, as the window has its own.
pub fn run(arguments: Arguments) -> anyhow::Result<()> {
    match arguments.command {
        None => editor::run(arguments.pair),
        Some(command) => {
            let runtime = tokio::runtime::Runtime::new()?;
            let result = runtime.block_on(execute(command));
            // Quitting must not wait for a slow website.
            runtime.shutdown_timeout(LAST_WORK);
            result
        }
    }
}

async fn execute(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Serve => service::start::serve().await,
        Command::Status => status().await,
        Command::Press { component, .. } => {
            let client = client().await?;
            match component {
                Some(component) => pressing::press(&client, &component).await,
                None => pressing::list(&client).await,
            }
        }
        Command::Page { name, phone } => Ok(client().await?.turn(&name, phone.as_deref()).await?),
        Command::Pair => pair().await,
        Command::Usb { serial, off } => use_usb(serial, !off).await,
        Command::UsbSetup { show } => usb_setup(show).await,
        Command::Autostart { state } => Ok(autostart::set(state == Switch::On)?),
        Command::SelfUpdate => self_update().await,
        Command::Quit => Ok(client().await?.quit().await?),
        Command::Restart { if_running } => restart(if_running).await,
    }
}

async fn client() -> anyhow::Result<Client> {
    let bus = Connection::session()
        .await
        .context("Temoto needs a desktop session")?;
    Ok(Client::new(&bus).await?)
}

async fn restart(only_running: bool) -> anyhow::Result<()> {
    let client = client().await?;
    let mut changes = client.changes().await?;
    match client.quit().await {
        Err(ClientError::NotRunning) if only_running => return Ok(()),
        Err(ClientError::NotRunning) => {}
        // The service may be gone before its answer is out, so only its end counts.
        _ => {
            let stopped = async { while changes.next().await.is_some() {} };
            tokio::time::timeout(STOPS_WITHIN, stopped)
                .await
                .context("the running service does not stop")?;
        }
    }
    launch::serve().await?;
    Ok(())
}

async fn self_update() -> anyhow::Result<()> {
    if !temoto_update::is_by_script(&launch::program()?) {
        bail!("Temoto was not installed by install.sh. Update it the way you installed it.");
    }
    let current = temoto_update::current();
    let Some(latest) = temoto_update::look().await? else {
        println!("Temoto {current} is the latest version.");
        return Ok(());
    };
    println!("Updating Temoto {current} to {latest}");
    Ok(temoto_update::install(latest, true).await?)
}

async fn status() -> anyhow::Result<()> {
    let status = client().await?.status().await?;
    let plugged = usb_phones().await?;
    let mut out = io::stdout().lock();
    if status.phones.is_empty() {
        writeln!(out, "No phone is paired. Pair one with: temoto pair")?;
    }
    for phone in &status.phones {
        let way = match phone.connected {
            Some(Way::Network) => "connected over the network",
            Some(Way::Usb) => "connected over USB",
            None => "not connected",
        };
        writeln!(out, "{}: {way}", phone.name)?;
    }
    for phone in plugged {
        let state = if status.usb_blocked.contains(&phone.serial) {
            "on, but not allowed yet; run: temoto usb-setup"
        } else if status.usb.iter().any(|usb| usb.serial == phone.serial) {
            "on"
        } else {
            "off"
        };
        writeln!(out, "USB {} ({}): {state}", phone.serial, phone.name)?;
    }
    Ok(())
}

async fn pair() -> anyhow::Result<()> {
    let client = client().await?;
    let mut changes = client.changes().await?;
    let known = client.status().await?.phones.len();
    let code = QrCode::new(client.open_pairing().await?)?;
    // Not every scanner reads inverted codes, and most terminals are dark: draw the light parts.
    let picture = code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .build();
    println!("{picture}\nScan this with Temoto on your phone, or connect it and compare digits.");
    let mut asked = None;
    loop {
        let status = client.status().await?;
        if let Some(comparing) = &status.comparing
            && asked.as_ref() != Some(comparing)
        {
            let question = format!("Does {} show {}? [y/N] ", comparing.name, comparing.digits);
            let same = tokio::task::spawn_blocking(move || confirm(&question)).await??;
            client.answer_digits(&comparing.digits, same).await?;
            asked = Some(comparing.clone());
        }
        if !status.pairing && status.comparing.is_none() {
            return ended(&status, known);
        }
        if changes.next().await.is_none() {
            bail!("Temoto's service has stopped");
        }
    }
}

fn ended(status: &Status, known: usize) -> anyhow::Result<()> {
    if status.phones.len() > known {
        println!("Paired.");
        Ok(())
    } else {
        bail!("no phone was paired");
    }
}

fn confirm(question: &str) -> io::Result<bool> {
    let mut out = io::stdout().lock();
    write!(out, "{question}")?;
    out.flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes"))
}

async fn use_usb(serial: String, on: bool) -> anyhow::Result<()> {
    let client = client().await?;
    let known = client.status().await?.usb;
    let name = match known.into_iter().find(|usb| usb.serial == serial) {
        Some(usb) => usb.name,
        None => usb_phones()
            .await?
            .into_iter()
            .find(|phone| phone.serial == serial)
            .map(|phone| phone.name)
            .context("no such phone is plugged in; see `temoto status`")?,
    };
    client.use_usb(&UsbDevice { serial, name }, on).await?;
    Ok(())
}

async fn usb_setup(only_show: bool) -> anyhow::Result<()> {
    let status = client().await?.status().await?;
    if status.usb.is_empty() {
        bail!("choose a phone first with: temoto usb SERIAL");
    }
    let rule = usb_rule::text(status.usb.iter().map(|usb| usb.serial.as_str()))?;
    println!("{}:\n{rule}", usb_rule::PATH);
    if only_show {
        return Ok(());
    }
    let is_asked = io::stdin().is_terminal();
    if is_asked && !confirm("Install this rule? [y/N] ")? {
        return Ok(());
    }
    usb_rule::install(&rule)?;
    println!("Installed. Your phone connects by itself now.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    use super::*;

    #[test]
    fn the_command_line_is_sound() {
        Arguments::command().debug_assert();
        let is_right = |line: &str| Arguments::try_parse_from(line.split(' ')).is_ok();
        assert!(is_right("temoto press Lamp"));
        assert!(is_right("temoto press --list"));
        assert!(!is_right("temoto press"));
        assert!(!is_right("temoto press Lamp --list"));
    }
}
