# The todayclasses program

A small Rust program that does all the timetable work: it downloads the calendars (up to five), expands repeating classes, reads study
guide pages, finds changes and keeps an offline copy. It answers and exits; nothing stays running.

Everything else in this repository only shows its answers:

| Used by | How |
|---|---|
| [linux/](../linux/README.md) | Installed as the `todayclasses` command, which the Plasma widget runs. Reminders come from here too |
| [android/](../android/README.md) | Built for Android and packed in the app |
| [streamdeck/](../streamdeck/README.md) | The key runs the installed command, and watches its files in order to notice changes |

`linux/install.sh` and `android/build.sh` build it. They read its `--json` output, so after changing that or the names of
its files, check all three. `todayclasses help` lists the commands. In that output, `days` has every
calendar's classes and `mine_days` only the user's own; the countdown, the reminders and the Stream Deck key use the second.

## Development

```bash
cargo test                                   # parser and agenda tests
TODAYCLASSES_HOME=/tmp/tc cargo run -- set-url "file://$PWD/tests/fixtures/sample.ics"
TODAYCLASSES_HOME=/tmp/tc cargo run -- --now 2026-12-15T12:00:00+02:00 --days 5
```

Course links use the study guides' public JSON API (`/api/course/<id>` and
`/api/realizations/course/<id>`), the same one their web pages use.

`tests/fixtures/sample.ics` covers weekly recurrence, EXDATE, a moved session
(RECURRENCE-ID), a Windows time-zone name, UTC times, all-day and cancelled
events, an alarm inside an event, and a daylight-saving change.
