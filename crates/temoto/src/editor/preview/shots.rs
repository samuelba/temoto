//! Pages for the pictures in `docs/screenshots`, which its `render.sh` draws.

use temoto_deck::{IconSource, Key as DeckKey};
use temoto_system::apps::App as Installed;

use super::*;

#[test]
fn a_sideways_page_for_coding() {
    let mut app = app();
    app.status.knows_front = true;
    app.status.phones[0].knows = ["turn".to_owned()].into();
    let editor = Installed {
        id: "code".to_owned(),
        name: "Visual Studio Code".to_owned(),
        icon: None,
    };
    let _ = app.update(Message::AppsFound(vec![editor]));
    edit(&mut app, Edit::Turn(Orientation::Landscape));
    edit(&mut app, Edit::RenameProfile("Sideways".to_owned()));
    let _ = app.update(Message::PageChosen(Some(Template::Coding)));
    edit(
        &mut app,
        Edit::FollowApps(vec!["code".to_owned().into()], None),
    );
    render(&app, "docs-sideways");
}

fn button(app: &mut App, kind: Kind, (label, icon): (&str, &str), color: Option<u32>, at: usize) {
    let at = u8::try_from(at).unwrap();
    let area = Area::new(at % 3, at / 3, 1, 1);
    edit(app, Edit::Create(kind, Some(area)));
    let created = app.draft.as_ref().unwrap().selected().unwrap().clone();
    let style = Style {
        label: Some(label.to_owned()),
        icon: Some(IconSource::Library(icon.to_owned())),
        background: color.map(|color| {
            let [_, red, green, blue] = color.to_be_bytes();
            Rgb([red, green, blue])
        }),
        ..Style::default()
    };
    edit(app, Edit::Change(Component { style, ..created }, None));
}

#[test]
fn a_page_of_buttons_with_several_steps() {
    let mut app = app();
    app.status.keys = KeyAccess::Allowed;
    app.status.phones[0].knows = ["on".to_owned(), "hold".to_owned()].into();
    edit(&mut app, Edit::AddPage);
    edit(&mut app, Edit::RenamePage("Buttons".to_owned()));
    edit(&mut app, Edit::SetGrid(Grid::new(3, 5).unwrap()));
    let website = |url: &str| Kind::Website {
        url: url.to_owned(),
    };
    let command = |script: &str| Kind::Command {
        script: script.to_owned(),
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    let keys = |code, name: &str| {
        Kind::Shortcut(Shortcut {
            modifiers: [Modifier::Ctrl, Modifier::Shift].into(),
            key: Some(DeckKey {
                code,
                name: name.to_owned(),
            }),
        })
    };
    let buttons = [
        (
            website("example.com"),
            ("Browser", "globe"),
            Some(0x2f_6fed),
        ),
        (website("mail.example.com"), ("Mail", "mail"), None),
        (website("cal.example.com"), ("Calendar", "calendar"), None),
        (keys(50, "M"), ("Mute call", "mic-off"), None),
        (command("code"), ("Editor", "code"), Some(0x7a_4fd0)),
        (command("chat"), ("Chat", "message-circle"), Some(0x12_806a)),
        (command("foot"), ("Terminal", "terminal"), None),
        (
            Kind::Output { device: None },
            ("Headphones", "headphones"),
            None,
        ),
        (command("lamp"), ("Desk lamp", "lightbulb"), Some(0xff_c861)),
        (keys(31, "S"), ("Screenshot", "camera"), None),
        (command("backup"), ("Back up", "hard-drive"), None),
        (
            command("off"),
            ("Screen off", "monitor-off"),
            Some(0xc2_3b4b),
        ),
    ];
    for (at, (kind, face, color)) in buttons.into_iter().enumerate() {
        button(&mut app, kind, face, color, at);
    }
    let steps = vec![
        Step::Website {
            url: "https://calendar.example.com".to_owned(),
        },
        Step::Wait { tenths: 20 },
        Step::Command {
            script: "code ~/projects/website".to_owned(),
            shell: Shell::Plain,
        },
        Step::PlayPause,
    ];
    let face = ("Start work", "list-checks");
    button(&mut app, Kind::Sequence { steps }, face, None, 12);
    render(&app, "docs-steps");
}
