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
calendar's classes and `mine_days` only the user's own, without cancelled and all-day ones; the countdown, the reminders and the Stream Deck key use the second.
`schedule` is there only with `--schedule`: every day of the week view, also empty ones and finished classes. It begins `--from` so many days from today, or with `--from next` from the first day that has classes if the days from today have none (`from` tells where). `next` is the first day with classes from today on, `later` the first one after the days shown. A class has `change` if it changed in the last week, and `important` if the user marked it. With `--hidden`, `days` and `schedule` have hidden classes too, marked `hidden` with `class_hidden` or `course_hidden`. `hidden` lists every hidden course and class that is not over; `mine_days` never does.

## Development

Needs Rust 1.89 or newer.

```bash
cargo test                                   # parser and agenda tests
echo "file://$PWD/tests/fixtures/sample.ics" | TODAYCLASSES_HOME=/tmp/tc cargo run -- set-url
TODAYCLASSES_HOME=/tmp/tc cargo run -- --now 2026-12-15T12:00:00+02:00 --days 5
```

Course links use the study guides' public JSON API (`/api/course/<id>` and
`/api/realizations/course/<id>`), the same one their web pages use.

## Rules that are easy to break

- **Links are secret.** They are never an argument in a command, because other programs can read those: use the terminal's question, stdin
  or `--link-file` (a file of mode 0600, deleted after reading). `redact()` in `store.rs` cleans every error message.
- **Names come from outside.** Put `--` before a course name or link in a command, as it may begin with `--`.
- **The newest version of a class wins,** whatever order the calendar lists them in: first `SEQUENCE`, then the time stamps.
- **An entry that can't be read is a warning,** not a removed class. `status` and each calendar then have a `warning` in the JSON.
- **Every file is replaced in one step and private** (0600, in folders of mode 0700), and changed under a lock.
- **A calendar has limits:** 32 MB, 1000 repeats of a class, 20 000 classes and 5 seconds for repeats. A `file://` link must be an ordinary file.

`tests/fixtures/sample.ics` covers weekly recurrence, EXDATE, a moved session
(RECURRENCE-ID), a Windows time-zone name, UTC times, all-day and cancelled
events, an alarm inside an event, and a daylight-saving change.
