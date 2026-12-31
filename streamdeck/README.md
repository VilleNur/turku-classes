# Turku Classes on a Stream Deck

**Next Class** shows your current or next class with a countdown, on a key or a dial. It is an optional plugin for
[OpenDeck](https://github.com/nekename/OpenDeck), free software for using a Stream Deck on Linux. Without a Stream Deck you
don't need any of this.

![Three keys: the next class with its time and room, its whole day, and the next day that has classes](../docs/key.png)

## Install

You need OpenDeck, Turku Classes itself ([linux/](../linux/README.md)), Git and Rust 1.89 or newer. In the folder that has `turku-classes`:

```bash
turku-classes/streamdeck/install.sh
```

The first build needs the internet: it downloads the libraries, and the small core of
[Ville's OpenDeck plugins](https://github.com/VilleNur/Ville-opendeck-plugins), always in the version this key was tested with. You
don't have to install the other plugins.

Restart OpenDeck the first time, so that **Next Class** appears in its action list, and drag it onto a key or a dial. Run
the script again after an update; that doesn't need a restart. `install.sh --no-load` leaves the running OpenDeck alone.

## Use

It reads the same timetable as the Turku Classes widget by running `todayclasses agenda --json`. It shows only the calendars marked
as *My classes*. Hidden and added courses carry over, and the timetable still refreshes itself every 15 minutes. The calendar link is set in Turku Classes. When there is nothing to show (no link, no upcoming classes, or
Turku Classes not installed), the key shows only the logo (the orange). Its settings say why.

- **First view:** the next class, with its start and room large and the course name small. The top line has the day, *Mon 11.1.* from a week ahead, and counts down when the class is near: *in 25 min*, then *Now · 45 min left* with a progress bar.
- **Press the key:** the whole day of that class, or what is left of it, with the number of classes on the top line. With one or two classes there is space for the names too, and with six or more the last line counts the rest. Press again to go back.
- **Hold the key:** the next day that has classes, and the one after that if you hold again, up to five such days. Holding works after 0.6 s, before you let go. The first view comes back after 20 s.
- **Colours:** amber for today, blue for tomorrow, coral when the class starts soon (15 minutes, unless you choose otherwise), mint during the class and light blue for later days.
- **The text** is as large as fits, with long words broken at a syllable; what still doesn't fit ends in "…". The strip of a dial also shows a clock with hands set to the start time.
- **Red "!" in a corner on the left (on the strip *Stale timetable*):** the timetable couldn't be updated, so it may be old. It is tried again every minute. After the computer wakes up the plugin gives the network a few seconds, and shows the mark only if updating still fails after two minutes, or at once if you refresh by hand or the Turku Classes program is missing.
- **Dial:** turn through upcoming classes, press or tap to go back to the next one (press again to refresh), hold or long-touch to do both at once. When a refresh is done, OpenDeck shows a tick, or a warning if it failed. It returns to the next class after 20 s. If you turn it while it is pressed, only the turn counts.
- Cancelled and all-day items are skipped. There are English and Finnish labels.

Some of the settings, for each key and dial. The menu shows only those that matter there:

| Setting | Choices |
|---|---|
| First view | **Next class**, or its whole day |
| Large text | **Time and room**, or the course name |
| Press | **Switch between class and day**, go through the following classes (2/4, 3/4 …), or nothing |
| Hold | **Next day that has classes**, back to the first view, refresh, or nothing. On a dial: **next class and refresh**, or only one of the two |
| Course name | **Short**: *Linear Algebra, lecture MATH1234-3001* becomes *Linear Algebra*. Or without the code, or the full name. Two different courses never get the same name: then more of it is shown |
| Room | **Short**: *AGO sh250, Agora seminaarihuone 250* becomes *AGO sh250*, and of several rooms *MED C202 +1*. Or the full name, or hidden |
| Countdown | On the top line **from 90 minutes before**, from another time (15 minutes to 3 hours), or off |
| Class time | When the course name is large: **on the top line**, only the start there, or under the name |

OpenDeck keeps the layout and each key's settings in `~/.config/opendeck/`, not here.

## Development

| Path | What it is |
|---|---|
| `src/main.rs` | The plugin |
| `dev.deckplugins.nextclass.sdPlugin/` | What OpenDeck reads: manifest, icons, the strip's layout and the settings page |

- `cargo test` runs the tests.
- To use a newer core, change `rev` in `Cargo.toml` and run `cargo update deck-sdk`. To try one that isn't published yet, add
  `--config 'patch."https://github.com/VilleNur/Ville-opendeck-plugins".deck-sdk.path="/path/to/its/sdk"'` to the cargo command,
  and don't commit the `Cargo.lock` that comes from it.
- `fakedeck` in [Ville's OpenDeck plugins](https://github.com/VilleNur/Ville-opendeck-plugins) plays OpenDeck's part and saves pictures of the key and the strip, without the device. Give
  it the installed folder, `~/.config/opendeck/plugins/dev.deckplugins.nextclass.sdPlugin`.
- `NEXTCLASS_NOW` (unix seconds) pins the clock. `TODAYCLASSES_HOME` points `todayclasses` at another data folder, for
  example one using `core/tests/fixtures/sample.ics`.
- The log is `~/.local/share/opendeck/logs/plugins/dev.deckplugins.nextclass.sdPlugin.log`.
- Keep the ID `dev.deckplugins.nextclass`: OpenDeck saves keys under it, and with another ID every key must be added again.
