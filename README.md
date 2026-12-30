<h1 align="center">Temoto</h1>

<p align="center">
  <img src="docs/temoto-logo.svg" width="96" alt="Temoto logo">
</p>

<p align="center">
  <b>A macro pad and control deck for the Linux desktop, on your Android phone or tablet</b>
</p>

Temoto (手元, at hand) turns an Android phone or tablet into a control deck for your Linux
desktop: volume, microphone, media, timers, apps, websites, commands and system stats, on pages you
arrange yourself. It works over Wi-Fi or a USB cable, without an account or a server in between.

Put an old phone beside your keyboard, and it is a macro pad with a touchscreen, a media remote and
a system monitor in one: its buttons start apps, open websites, press keyboard shortcuts, type text
and run your own shell commands. Temoto is free and open source.

![Temoto's editor: the components on the left, a page at the phone's proportions in the middle, and the settings of the page on the right](docs/screenshots/editor.webp)

<p align="center">
  <img src="docs/screenshots/home.webp" width="260" alt="The deck on a phone: clock, the song that plays, volume, microphone, a countdown and buttons for the browser, files and turning the screen off">
  <img src="docs/screenshots/system.webp" width="260" alt="A second page on the phone: graphs of the CPU load and the network, memory, disk, temperature and fan of the computer, and the phone's battery">
</p>

<p align="center">
  <img src="docs/screenshots/coding.webp" width="400" alt="A phone held sideways with a dark page for coding: buttons that press shortcuts, the song that plays, a clock, a countdown, CPU load and memory">
  <img src="docs/screenshots/sideways.webp" width="400" alt="A phone held sideways with a light page: volume, clock, the song that plays, microphone, memory, CPU load and four buttons">
</p>

## Install

On the computer:

```sh
curl -fsSL https://github.com/samuelba/temoto/releases/latest/download/install.sh | sh
```

This installs Temoto for your user, without sudo, to `~/.local/bin/temoto`, with its desktop entry
and icons. It runs on x86_64 and aarch64. With [minisign](https://jedisct1.github.io/minisign/) or
rsign installed, the script also checks the release's signature.

On the phone, install Temoto from
[Google Play](https://play.google.com/store/apps/details?id=dev.samuelba.apps.temoto), or download
`temoto-<version>.apk` from the [latest release](https://github.com/samuelba/temoto/releases/latest)
and open it. The app needs Android 10 or newer.

### Updates

Once a day, Temoto asks GitHub whether there is a new release, and tells you once. Open its window
and press **Update**, or run `temoto self-update`. Temoto only installs releases that are signed
with its key. Phones reconnect by themselves. To look only when you want to, turn the daily look off
under **Phones**.

The app on the phone does not look for updates itself. When the computer has a newer Temoto, the
app's settings offer the download, or open Google Play if the app came from there. The two need not
have the same version: what an app is too old for says **Update the app** in its place.

### Uninstall

```sh
curl -fsSL https://github.com/samuelba/temoto/releases/latest/download/install.sh | sh -s -- --uninstall
```

Your deck and paired phones stay in `~/.config/temoto`, and the key that phones know this computer
by in `~/.local/share/temoto`.

### Earlier versions of your deck

Before the first change of a day, Temoto keeps the deck as it was, in `~/.config/temoto/backups`.
The last seven are under **Earlier versions**, below the settings of the profile. Going back is a
change like any other, so you can undo it. If Temoto ever cannot read your deck, it says so, keeps
the file there too, and offers the latest version that it can read.

## Pair a phone

1. Open Temoto on the computer and press **Pair a phone**.
2. Open Temoto on the phone and scan the code.

Without a camera, pick the computer from the list on the phone, or enter its address. Both screens
then show six digits. Confirm on the computer if they are the same.

Wi-Fi needs both on the same network. If a firewall runs on the computer, open TCP port 47810, and
UDP port 5353 for the phone to find the computer by itself.

A phone can be paired with several computers, and shows the deck of one at a time. Switch in the
settings of the app, or with a tap on the connection icon in the corner of the deck. Each computer
has its own countdowns, and those ring whichever deck is shown.

### USB

To pair a phone over the cable, plug it in, press **Pair a phone** and then **Pair over USB**. The
steps to follow are shown there. For a phone that is paired already, open **Phones** and switch it on
under **USB cable**.

The first time, press **Allow** and enter this computer's administrator password: this installs a
udev rule that lets your user talk to this phone. `temoto usb-setup --show` prints it. Android then
asks whether to open Temoto for the cable. USB debugging is not needed.

While Temoto uses the cable, file transfer to that phone is off. Phones that you did not switch on
are left alone.

### The phone's screen

The screen stays on while the deck is shown, and dims after five minutes without a touch. The dimmed
deck reacts to the first touch. After half an hour, only a clock is left on a black screen, at
another place every minute, and the next touch only wakes the deck up. The deck also moves by a hair
every minute, so that nothing burns in. It wakes up when a countdown ends, and when the computer
turns the page, such as to that of the app you use. The settings of the app change all of that and
the face of the clock, or leave the screen to the phone.

### Countdowns while the app is closed

A countdown also rings while you use another app, while the phone sleeps and after a restart, with a
notification that has a **Stop** button. When you start the first one, the app asks for what this
needs: notifications, and alarms at an exact time. Without the second, Android may let it ring some
minutes late. The settings of the app say what is missing.

## What goes on a page

| | |
|---|---|
| **Volume** | A slider, upright or lying, that mutes with a tap. Or buttons for up, down and mute. |
| **App volume** | The same slider for a single app, such as the browser. Apps can be picked while they play something. |
| **Sound output** | Lets the sound go to the speakers or headphones you pick, and is lit while it does. Or goes to the next one with every press, and shows which it is. |
| **Microphone** | Mutes and unmutes, and shows which it is. |
| **Microphone level** | A slider for how loud the microphone is. |
| **Media** | Play, pause, previous and next for the player used last, or one you pick. With enough room it shows how far the track is, and a drag goes elsewhere in it. A single row of three cells already has room for title, artist and cover. |
| **App** | Starts an installed app. |
| **Website** | Opens an address in the computer's browser, and shows the [website's own icon](#icons-of-websites). |
| **Command** | Runs a [shell command](#commands) and shows whether it runs, worked or failed. It can ask first, and [show how things are](#showing-how-things-are), such as whether the light is on. |
| **Shortcut** | Presses [keys](#shortcuts-and-text) on the computer, such as Ctrl + Shift + T or a media key. |
| **Type text** | Types a text into the window in front, and Enter after it if you like. |
| **Touchpad** | Moves the pointer of the computer, clicks, scrolls and zooms, [like that of a laptop](#touchpad). |
| **Several steps** | Does [several things](#several-steps-and-long-presses) with one press. |
| **Go to page** | Turns to another page, without swiping. |
| **Clock, countdown, stopwatch** | Run on the phone, also while the computer is away: the phone remembers its deck. When a countdown ends, the computer can show a message and play a sound, even if the phone is gone by then. The phone [rings too](#countdowns-while-the-app-is-closed). Hold a countdown on the phone to set another time there; it counts until you change the time on the computer. The stopwatch can show milliseconds. The clock has digits or hands. |
| **System** | Load, memory and temperature of CPU and GPU, RAM, swap or both, the speed of the network in MB/s or Mbit/s, what all disks or one of them read and write, the used or free space of a disk, a fan of the computer or the graphics card, and the batteries of the computer, the phone and Bluetooth devices, as a value, a bar or a graph. Two values at once have two colors: ↓ received and ↑ sent, R read and W written. Temperatures are in °C or °F, and can change the background once it gets warm. |

Drag components onto the page, move them, and pull their edges to resize them. Every component can
have its own label, icon and colours. Icons come from the app or the website, from
[Lucide](https://lucide.dev), or from your own SVG or PNG. What you take off a page stays under
**Yours**. Click with Shift or Ctrl to select several, and move, colour or delete them together.
The colours that your deck uses already are below every colour picker, to use them again.

Copies are independent: changing one leaves the other alone. Ctrl+C and Ctrl+V also take components
to another page or profile, arranged as they were if there is room. A page and a profile have
**Duplicate** in their settings.

**+** above the phone adds a page: an empty one, or one for meetings, media, coding or the system,
which you change like any other. The keys on the page for coding are those of VS Code.

A profile holds pages, a grid, the way the phone is held and a dark or light look. Each phone shows
one profile, so a tablet can have its own. Connected phones follow every change at once.

All pages have the grid of their profile. **Grid of this page** gives a single page more or fewer
columns and rows, and leaves the others as they are.

### Pages that follow your apps

Under **Follows apps** in the settings of a page, choose the apps it is for. While one of them is in
front on the computer, connected phones show that page. Afterwards they return to the page before,
unless you turned to another one yourself.

![The editor with a page for coding on a phone held sideways, which follows Visual Studio Code](docs/screenshots/editor-sideways.webp)

**Only some windows of an app (experimental):** type a part of the window title below an app, and the
page is only for windows with that title. The title of a browser is that of its open tab, so a page
for Chrome with `YouTube` shows while you watch a video, and not on other websites. Upper and lower
case are the same. If several pages fit, the one with the longest title wins, then the first page.
Websites choose their titles themselves: a search for YouTube has that word in it too, and a page
stops following when a website changes its title.

This needs a desktop that tells which app is in front: COSMIC, or one with the protocol
`wlr-foreign-toplevel-management`, such as Sway and Hyprland. GNOME and KDE Plasma do not tell, so
the setting is hidden there.

### Export and import

With no component selected, **Export** under **Profile** saves the profile as a `.temoto` file, with
the components it shows and your own icons. **Import** adds the profile of such a file next to
those you have, on this or another computer. If the name is taken, it gets a number, such as
`Phone (1)`. Apps, players and devices are found by name, so they work where the same ones exist. An
app's own icon comes from the computer too, unless you chose another.

The file holds your commands and texts as you typed them. Look for passwords in them before you give
it to others, and look at the commands, shortcuts and texts of a file you got before you use them.
Until you choose the profile for a phone, nothing in it runs, but its websites are asked for
[their icons](#icons-of-websites). After that, commands that
[show how things are](#showing-how-things-are) run by themselves.

### Icons of websites

The computer gets the icon from the website itself, without an icon service in between: it opens
the start page, such as `https://example.com`, and loads the icon named there. The rest of the
address you typed is not sent. The icon is kept for a month before the computer looks again. A
globe stands for websites that cannot be reached or have no icon as PNG, ICO, JPEG or WebP. If you
choose an icon yourself, the website is not asked.

### Commands

A command starts in your home folder, and you choose what runs it:

| Runs in | What that means |
|---|---|
| **Plain** | `sh`, with the environment of your session. It does not read `.bashrc`, so it is quick and does not depend on your settings. |
| **Your shell** | Your login shell as in a terminal, so aliases, functions and `PATH` from `.bashrc` or the like work. |
| **Terminal** | The same in a new terminal window, which stays open until you press Enter. For commands that print something or ask. |

A command can have several lines. The button next to its name opens a dialog with more room to
write.

**Try it** runs the command from the editor. When one fails, there or from the phone, the end of its
error output is shown below it. The phone only says that it failed.

#### Showing how things are

Under **Shows**, give a second command that finds out what the button is about:

- **On or off** fills the button while that command ends with 0, such as
  `systemctl is-active -q bluetooth`. It gets the accent, or the **Colors while it is on** that you
  choose.
- **A text** shows the first line that it prints, such as `date +%V` for the week.

It runs by itself: every few seconds or minutes, as you choose, and after every press. It only does
so while the button's page is on a phone and the computer is not locked, and is stopped after 10
seconds. It uses the same shell as the command, but never opens a terminal.

### Shortcuts and text

Your desktop decides whether programs may press keys. The first time you add a **Shortcut** or **Type
text**, press **Allow** in its settings and then agree in the desktop's dialog. The desktop
remembers that. This takes the RemoteDesktop portal, which GNOME, KDE Plasma and COSMIC have.

To choose a shortcut, click it and press the keys. The desktop keeps some to itself, such as those
with Super, so there are switches for the modifiers and a list of other keys, up to F24. A shortcut
is kept by the place of its key, so it stays the same key when you change the layout.

A text can have several lines, and every new line presses Enter. In many chat apps that sends what is
typed so far.

Texts are saved as you typed them, and whoever holds the phone can type them. Do not put passwords
there.

### Touchpad

A **Touchpad** can be as large as a whole page. Your fingers do what they do on a laptop:

| On the phone | On the computer |
|---|---|
| Move one finger | Moves the pointer, further when the finger is faster |
| Tap with one, two or three fingers | Left, right or middle click |
| Tap, touch again and move | Drags |
| Move two fingers | Scrolls |
| Pinch with two fingers | Zooms |
| Swipe with three fingers | Goes to the workspace beside, above or below |

In its settings you choose how fast the pointer is and which way it scrolls, and add a left and a
right button along the bottom. As a swipe on the touchpad does not turn the page, it has small
arrows for that in its top corners, which you can turn off. On every page you can also swipe along the
dots at the edge of the screen, or tap on either side of them.

The first time, press **Allow** in its settings and agree in the desktop's dialog, also if Temoto may
press keys already: the desktop asks about the pointer separately. This takes the same RemoteDesktop
portal, which knows no pinches or swipes. So zooming is Ctrl and the mouse wheel, which most but not
all apps understand, and workspaces are switched with the usual shortcuts of your desktop: Ctrl +
Super and an arrow, or on GNOME Super + Alt with ← and →, and Ctrl + Alt with ↑ and ↓. If you
changed them, three fingers do nothing or something else.

The pointer is smoothest over USB. Over Wi-Fi, movements can arrive late and several at once, mostly
right after you touch the touchpad again. The pointer then pauses for a moment and glides after your
finger instead of jumping. To make that rare, the app asks Android to keep the phone's Wi-Fi from
saving power while you use the touchpad and for a minute after that, and keeps the connection busy
for ten seconds after your finger rests. Not every phone's Wi-Fi follows that fully.

### Several steps and long presses

**Several steps** does up to 20 things in turn: start an app, run a command, open a website, press a
shortcut, type a text, turn the page, switch the sound or the microphone, play or pause, and wait.
Every button that starts or switches something can also do steps on a **long press**, set in its
settings.

![The editor with a page of buttons, and the steps of the button "Start work" on the right: a website, a wait, a command, and play or pause](docs/screenshots/editor-steps.webp)

- A step begins when the one before is done, and the first that fails ends it. The editor says which
  one that was. An app counts as done once it was started, so add a **Wait** before you type into it.
- After 30 seconds a command goes on by itself, and the next step begins.
- When the computer's screen is locked meanwhile, the steps that are left are not done.
- **Ask before running it** is about a tap. A long press never asks.

### Keys

| Key | Does |
|---|---|
| Shift or Ctrl + click | Select one more component, or leave it out |
| Ctrl+A | Select all on the page |
| Arrows | Move what is selected |
| Shift + arrows | Resize the selected component |
| Delete | Take what is selected off the page |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut and paste what is selected |
| Ctrl+D | Duplicate it |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Ctrl+F | Search the components |
| ↑ ↓ and Enter | Choose an app or icon while you search |
| Ctrl+Enter | Use a status command that you typed, or close the dialog of a command or text |
| Esc | Close a dialog, or select nothing |
| Ctrl+Q | Close the window |

## The background service

Temoto serves phones from the background, with an icon in the panel. Closing the window does not
disconnect them. The window starts the service when it does not run yet. To start it with your
session, turn that on under **Phones**, or run `temoto autostart on`.

```sh
temoto status              # paired phones, and phones on USB
temoto pair                # pair from the terminal
temoto press "Lamp"        # do what a tap on a component does; --list shows them all
temoto page Media          # turn the connected phones to a page; --phone NAME for only one
temoto usb SERIAL          # use a phone over USB; --off to stop
temoto usb-setup --show    # the udev rule, without installing it
temoto self-update         # install the latest release
temoto restart
temoto quit
```

With `temoto press` and `temoto page`, shortcuts of your desktop and scripts can use the deck too.
Such a press does not ask first.

## Security

- Phone and computer talk over TLS 1.3. Each has its own key, and both remember the other's from
  pairing. A phone that was not paired gets nothing.
- The code to scan holds a secret that works once and for two minutes.
- The phone never sends a command. It says which component was pressed, and the computer looks up
  what that means. Someone with your phone can press your buttons, but not run anything else, unless
  its profile has a touchpad. Remove a lost phone under **Phones**.
- With a **Touchpad** in its profile, a phone can click anything on the computer while the screen is
  not locked, as if it were a mouse. Only give one to phones that you would trust with your mouse. A
  phone without a touchpad in its profile cannot move the pointer. A new phone starts with the first
  profile, so keep the touchpad out of that one if you pair phones of others.
- Temoto presses keys and moves the pointer only after you allowed it on the computer. Allowing the
  pointer allows keys as well, but not the other way round. The desktop's token for that is in
  `~/.local/share/temoto/keyboard.ron`, readable only by you.
- While the computer's screen is locked, it starts no apps, websites or commands for a phone,
  presses no keys, does not move the pointer, and leaves the microphone and its level as they are.
  The phone says that the computer is locked. Volume and media still work, and the phone still shows
  what plays and the system stats. This works on GNOME, KDE Plasma, COSMIC and other desktops that
  tell systemd-logind about their lock screen (`LockedHint`). Some lock screens, such as swaylock, do
  not by themselves, and then nothing is held back.

## Build from source

The desktop app needs Rust (the stable toolchain):

```sh
cargo run --release
```

The Android app needs a JDK and the Android SDK:

```sh
cd android && ./gradlew :app:installDebug
```

`scripts/package.sh` builds both for installing, `--desktop` or `--android` only one of them. Then:

```sh
scripts/install.sh --from dist/temoto-<version>-x86_64-linux
adb install -r dist/temoto-<version>.apk
```

| Crate | What it holds |
|---|---|
| `temoto` | The editor (iced), the background service, the command line and desktop integration |
| `temoto-deck` | Components, pages, profiles and the rules of the grid |
| `temoto-protocol` | The messages between phone and computer |
| `temoto-link` | TLS, pairing, and the connections over the network and USB |
| `temoto-system` | Sound, media, apps, commands, icons and system stats |
| `temoto-ui` | Design tokens and controls |
| `temoto-update` | Looking for releases, checking their signature and installing them |

The Android app is in `android/`: `app`, `core/*` and one module per screen in `feature/*`. The
messages in `protocol/fixtures` are read and written by the tests of both sides.

`docs/screenshots/render.sh` draws the pictures above, and `docs/play-store/render.sh` those of Google
Play.

`cargo test --workspace` and `./gradlew test` run the tests. `TEMOTO_PREVIEW=<folder> cargo test
-p temoto preview` also writes pictures of the editor, drawn without a display, to that folder.

## License

MIT, see [LICENSE](LICENSE). The icons are from [Lucide](https://lucide.dev) (ISC) and the font of
the Android app is [Manrope](https://github.com/googlefonts/manrope) (SIL Open Font License).
