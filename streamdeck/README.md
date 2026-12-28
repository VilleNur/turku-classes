# Turku Classes on a Stream Deck

**Next Class** shows your current or next class with a countdown, on a key or a dial. It is an optional plugin for
[OpenDeck](https://github.com/nekename/OpenDeck), free software for using a Stream Deck on Linux. Without a Stream Deck you
don't need any of this.

![Three keys, each with a class, its start and its room](../docs/key.png)

## Install

You need OpenDeck, Turku Classes itself ([linux/](../linux/README.md)) and Rust 1.89 or newer. The key also uses the small SDK of
[Ville's OpenDeck plugins](https://github.com/VilleNur/Ville-opendeck-plugins), so clone that repository next to this one, into
a folder called `opendeck-plugins`:

```
some folder/
  turku-classes/      this repository
  opendeck-plugins/   only its sdk/ folder is used; the other plugins needn't be installed
```

In that folder:

```bash
git clone https://github.com/VilleNur/Ville-opendeck-plugins.git opendeck-plugins
turku-classes/streamdeck/install.sh
```

The key was last tested with commit `d11e562` of opendeck-plugins, which GitHub's own tests use too. If the build says that `Cargo.lock` needs
to be updated, the SDK there is a newer version: run `git checkout d11e562` in `opendeck-plugins`.

Restart OpenDeck the first time, so that **Next Class** appears in its action list, and drag it onto a key or a dial. Run
the script again after an update; that doesn't need a restart. `install.sh --no-load` leaves the running OpenDeck alone.

## Use

It reads the same timetable as the Turku Classes widget by running `todayclasses agenda --json`. It shows only the calendars marked
as *My classes*. Hidden and added courses carry over, and the timetable still refreshes itself every 15 minutes. The calendar link is set in Turku Classes. When there is nothing to show (no link, no upcoming classes, or
Turku Classes not installed), the key shows only the logo (the orange). Its settings say why.

- **Top line:** *in 25 min*, then *Now · 45 min left* (only *1 h 10 min left* when it is long) with a progress bar during the class, and the day and time for later ones: *Today 10:15–12*, *Thu 10:15–12* or, from a week ahead, *Fri 15.1. 10:15*. The end is left out when the text would be too small. Its default colours are amber for today, blue for tomorrow, coral when the class starts soon (15 minutes, unless you choose otherwise), mint during the class and light blue for later days.
- **Below that:** the course and room, and the time while the top line counts down. The text is as large as fits, in up to three lines, with long words broken at a syllable; what still doesn't fit ends in "…". The strip also shows a clock with hands set to the start time.
- **Red "!" in the bottom left corner (on the strip *Stale timetable*):** the timetable couldn't be updated, so it may be old. It is tried again every minute. After the computer wakes up the plugin gives the network a few seconds, and shows the mark only if updating still fails after two minutes, or at once if you refresh by hand or the Turku Classes program is missing.
- **Key:** press for the following classes (2/4, 3/4 …), hold to go back to the next one and refresh. Holding works after 0.6 s, before you let go. When the refresh is done, OpenDeck shows a tick, or a warning if it failed.
- **Dial:** turn through upcoming classes, press or tap to go back to the next one (press again to refresh), hold or long-touch as on the key. It returns to the next class after 20 s. If you turn it while it is pressed, only the turn counts.
- Cancelled and all-day items are skipped. There are English and Finnish labels.

Some of the settings, for each key and dial:

| Setting | Choices |
|---|---|
| Course name | **Short**: *Linear Algebra, lecture MATH1234-3001* becomes *Linear Algebra*. Or without the code, or the full name. Two different courses never get the same name: then more of it is shown |
| Class time | **On the top line**; only the start there; or under the name, with just the day on top. The strip always has a line for the times, unless only the start is chosen |
| Room name | **Short**: *AGO sh250, Agora seminaarihuone 250* becomes *AGO sh250*, and of several rooms *MED C202 +1*. Or the full name, or hidden |
| Hold | **Next class and refresh**, or only one of the two |

OpenDeck keeps the layout and each key's settings in `~/.config/opendeck/`, not here.

## Development

| Path | What it is |
|---|---|
| `src/main.rs` | The plugin |
| `dev.deckplugins.nextclass.sdPlugin/` | What OpenDeck reads: manifest, icons, the strip's layout and the settings page |

- `cargo test` runs the tests.
- `fakedeck` in opendeck-plugins plays OpenDeck's part and saves pictures of the key and the strip, without the device. Give
  it the installed folder, `~/.config/opendeck/plugins/dev.deckplugins.nextclass.sdPlugin`.
- `NEXTCLASS_NOW` (unix seconds) pins the clock. `TODAYCLASSES_HOME` points `todayclasses` at another data folder, for
  example one using `core/tests/fixtures/sample.ics`.
- The log is `~/.local/share/opendeck/logs/plugins/dev.deckplugins.nextclass.sdPlugin.log`.
- Keep the ID `dev.deckplugins.nextclass`: OpenDeck saves keys under it, and with another ID every key must be added again.
