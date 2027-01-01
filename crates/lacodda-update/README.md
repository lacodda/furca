# lacodda-update

Updates for a [Tauri](https://tauri.app) window: whether a newer version is out
on the channel somebody chose, what every version on the way brings, and putting
it in place on a press.

It stands on `tauri-plugin-updater`, which knows how each system replaces a
program, and does what that leaves to every application:

- **Two channels.** *Stable* offers finished versions. *Alpha* offers early
  builds of the next major version, `2.0.0-alpha.3`, and a finished version when
  it is newer.
- **A look once a day**, remembered over restarts, that can be turned off.
  Nothing is downloaded by it, and nothing is ever installed unasked.
- **The notes of every version somebody missed**, not of the newest alone.
- **A signature over the version.** An old installer, truly signed, does not pass
  for a new one.
- **A word for a copy that cannot replace itself** - unpacked by hand, or built
  without a key: the command that installs the newer version.
- **A way back.** What the program keeps is copied before the first early build,
  and without the copy there is no update.
- **Refusals in words**: no answer, not signed, could not be put in place.

It has no screens. It answers with plain types, and with the `ts` feature those
types export their TypeScript.

## Use

```toml
[dependencies]
lacodda-update = "0.1"
tauri-plugin-updater = { version = "2", default-features = false, features = ["rustls-tls"] }
```

```rust,ignore
use lacodda_update::{Program, Updater};

const PROGRAM: Program = Program {
    name: "app",
    releases: "https://github.com/ada/app/releases",
    variable: "APP_RELEASES",
    command: |early| match early {
        Some(tag) => format!("curl -fsSL https://example.com/install.sh | APP_VERSION={tag} sh"),
        None => "curl -fsSL https://example.com/install.sh | sh".to_owned(),
    },
};

tauri::Builder::default()
    .plugin(tauri_plugin_updater::Builder::new().build())
    .setup(|app| {
        let data = app.path().app_local_data_dir()?;
        let file = data.join("updates.json");
        app.manage(Updater::new(PROGRAM, Some(file), move |version| {
            std::fs::copy(data.join("app.db"), data.join(format!("before-alpha-{version}.db"))).map(|_| ())
        }));
        Ok(())
    })
```

Then, from the application's own commands:

| Call | What it does |
| --- | --- |
| `standing` | What is known, without asking anybody. |
| `look` | Asks for the newest release: now, or only if a day has passed. |
| `follow` | Changes the channel. |
| `look_daily` | Turns the daily look on or off. |
| `offer` | Every version on the way and what it brings, newest first. |
| `bring` | Brings the newer one down and holds it to its signature. |
| `install` | Puts it in place and starts it. |

`bring` takes what the program does when it is about to end.

The plugin reads its key from `tauri.conf.json`:

```json
{
  "plugins": {
    "updater": {
      "pubkey": "",
      "endpoints": ["https://github.com/ada/app/releases/latest/download/latest.json"],
      "requireSignedVersion": true
    }
  }
}
```

With an empty `pubkey` the window still hears of newer versions, and shows the
command.

## What it reads

Two small files of a release page, and never GitHub's API, which counts sixty
questions an hour from everybody behind one address:

- `channels.json`, on the page of the latest stable release: the version each
  channel offers now.
- `latest.json`, on the page of every release: its version, its notes, and the
  address and signature of the bundle for each system. This is the file Tauri's
  updater reads.

Both are written by [`furca release`](https://lacodda.github.io/furca/reference/release/),
which refuses to put out a bundle the product would not take. Any other way of
writing them will do. The environment variable named in `Program` points a
program at another place that answers the same way: a mirror, or the test server
of a rehearsal.

## Licence

MIT
