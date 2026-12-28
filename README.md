# Turku Classes

**A small app that shows your next classes, so you don't have to open the timetable service to check.** It is for
students in Turku: at the University of Turku, Turku AMK and Åbo Akademi. It works on a Linux computer and on an
Android phone.

![The timetable in light and dark, with made-up classes from three calendars](docs/widget.png)

*The Linux widget in light and dark, with made-up classes from three calendars.*

> **Unofficial.** This is a personal project, not made or checked by the universities, and it comes without promised
> support. It was [made with AI](#how-this-was-made). For exams and other important times, check your school's own
> timetable.

## What it is for

A timetable service shows whole weeks and needs a browser. Usually the question is only *what is next, when and where?*
Turku Classes answers that at a glance:

- **Next class first.** Finished classes and empty days are hidden. After a long break it still finds the next class.
- **Countdown and reminders.** A notification comes 10 minutes before a class, or at another time you choose.
- **Changes.** You are told when a class is moved, added or cancelled, or gets another room.
- **Several calendars in one timetable,** up to five, each with its own colour. For example two schools, if you study at
  both.
- **Other people's classes.** A partner's calendar can be shown in lighter text, without reminders. Only calendars marked
  as *My classes* count as yours.
- **Only your courses.** Hide the ones you don't attend, and add others from a course page or by pasting their times.
- **Works offline.** If an update fails, the timetable you already have stays.

It only shows classes. It has no homework, exam lists or month view.

## Which version do I need?

| You have | What you get | State |
|---|---|---|
| [**Linux**](#linux) with KDE Plasma 6 | An icon beside the clock, a desktop widget and a terminal command | In daily use |
| [**Android**](#android) 12 or newer | An app and a home screen widget | In use, but new and little tested |
| [**Stream Deck**](#stream-deck-opendeck) with OpenDeck, on Linux | A key that shows the next class; an extra for the Linux version | In daily use on one computer |
| [**Windows**](#windows) | Nothing at the moment | An old version existed, a new one may come |
| iPhone or Mac | Nothing | Not planned |

You can use the computer and the phone together. Each reads the same calendar link by itself, so neither needs the other.

## First, your calendar link

Turku Classes reads your timetable from a **calendar link**, also called an iCal, `.ics` or subscription link. Open or
make your own timetable in your school's service and look there for a calendar, share or iCal link. Copy it and paste it
in the settings of Turku Classes. The link is tried first, and saved only if it works.

| School | Calendar link | Adding a single course from its page |
|---|---|---|
| University of Turku | Works. From [lukkarit.utu.fi](https://lukkarit.utu.fi) | Works, from the [study guide](https://opas.peppi.utu.fi) |
| Turku AMK | Works with a public calendar; a student's own link is not tested yet. From [lukkari.turkuamk.fi](https://lukkari.turkuamk.fi) | Not possible, because its study guide only lets browsers in |
| Åbo Akademi | Not tested | Works, from the [study guide](https://studiehandboken.abo.fi) |

Other calendar links should work too, if they are in the usual iCalendar (`.ics`) format.

**Keep the link to yourself:** anyone who has it can read your timetable.

## Linux

This version has three parts, installed together:

- **Tray icon:** counts down to the next class. Click it to see the coming days.
- **Desktop widget:** the same list, always in view. Use either or both.
- **Terminal command:** `todayclasses` prints today and the next day with classes. The project was first called
  TodayClasses, and the command kept that name.

The widgets need **KDE Plasma 6**, so they don't work on GNOME and other desktops. You also need Git, Rust 1.89 or newer
and a C compiler, because the installer builds the program on your computer. It is made and used on CachyOS, which is based
on Arch Linux. Other distributions haven't been tried.

```bash
git clone https://github.com/VilleNur/turku-classes.git
turku-classes/linux/install.sh
```

It installs only for you and doesn't need the administrator password. Then:

1. **Show it:** the tray icon appears after you log out and in. For the desktop, right-click it, choose
   *Add or Manage Widgets* and pick Turku Classes.
2. **Set it up:** right-click the icon or widget, choose *Configure*, and paste your calendar link under *Timetable*.

To update, run `git pull` in the `turku-classes` folder and then the installer again. `linux/uninstall.sh` removes the
program. All settings and commands are in the [Linux guide](linux/README.md).

## Android

An app that lists the coming days, and a home screen widget that shows them without opening the app. Reminders also come
when the phone is asleep. It doesn't need a computer.

It isn't in the Play Store or F-Droid. [Obtainium](https://github.com/ImranR98/Obtainium), a free app that installs other
apps straight from GitHub, installs it from here and offers the updates: add
`https://github.com/VilleNur/turku-classes` there and press *Install*. The [Android guide](android/README.md) has the
steps, and how to build the app yourself. If you have version 3.0, read there
[how to move to 3.1](android/README.md#moving-from-30-to-31) first.

## Stream Deck (OpenDeck)

A Stream Deck is a small keyboard with a picture on each key. [OpenDeck](https://github.com/nekename/OpenDeck) is free
software for using one on Linux, and **Next Class** is a plugin for it: a key that shows your next class, its start and
its room.

![Three keys, each with a class, its start and its room](docs/key.png)

Press the key to see the classes after it, and hold it to go back to the next one. Shortly before a class it counts down,
and during the class it shows how much is left. It also works on the dials of a Stream Deck +.

It is optional and gets the timetable from the Linux version, so install that first. Building it also needs a second
project, [Ville's OpenDeck plugins](https://github.com/VilleNur/Ville-opendeck-plugins), because the key shares some code with
them. In the folder that has `turku-classes`:

```bash
git clone https://github.com/VilleNur/Ville-opendeck-plugins.git opendeck-plugins
turku-classes/streamdeck/install.sh
```

Keep the name `opendeck-plugins` at the end, because the key looks for a folder with that name. You don't have to install the
other plugins, but they may interest you too: weather, volume, timers and a system monitor, for example. More in the
[Stream Deck guide](streamdeck/README.md).

## Windows

**There is no Windows version to download at the moment.** The project began as a Windows app called TodayClasses, but its
source code was lost. The app also wasn't signed, so Windows' Smart App Control blocked it. The app isn't here; only its
[old guide](docs/windows-1.20.md) is kept, for reference.

A new one could use the same core program as the other versions. It may be made later, but there is no date or promise.
Until then, you can subscribe to the same calendar link in an ordinary calendar app.

## How it works

```
      your calendar links
              │
              ▼
      the core program          reads the calendars, finds the next
         (in Rust)              classes and notices changes
         │       │
         ▼       ▼
      Linux    Android          only show its answer
         │
         ▼
  Stream Deck key
```

The core program does all the timetable work, so a fix there helps every version. On a computer it runs for a moment when
it is needed and then exits.

**Privacy:** there is no account, server, advertising or tracking. Your links and courses stay on your own device, and a
link is never shown in full or in error messages. The app contacts only your calendars' addresses and, for courses you add
from a course page, the study guides, always over HTTPS. [SECURITY.md](SECURITY.md) tells what is kept, where, and how to remove it.

## How this was made

This app was **made with AI**. [Claude](https://claude.com/claude-code), an AI by Anthropic, wrote nearly all of the
current code, the tests and these guides. It did so in conversations with Ville, who owns the project and

- decided what the app should do and how it should look, and chose between suggestions,
- used it and said what was wrong or missing,
- approved what was installed and published.

Work on the current versions started in December 2026. The Linux version came first. It was written from the old Windows
app's guide, because that app's source code was gone. The phone app and the Stream Deck key followed. Changes made by
Claude are marked in the Git history with *Co-Authored-By: Claude*.

What this means for you:

- **The app itself contains no AI** and sends nothing to one. AI was only used to make it.
- **Mistakes are possible.** Automatic tests cover the parts that go wrong most easily, such as repeating, moved and
  cancelled classes and the change to summer time. In December 2026 other AI programs also looked for faults, and what they
  found was checked and fixed, but no person has reviewed the code.
- **The reasons are written down.** [REBUILD.md](REBUILD.md) tells what was decided and why, and what didn't work.

## Found a bug?

[Bug reports](https://github.com/VilleNur/turku-classes/issues) are welcome, but code contributions are not: this is a one-person project.
**Leave your calendar link and other private details out,** because reports are public. See [CONTRIBUTING.md](CONTRIBUTING.md), and
[SECURITY.md](SECURITY.md) for reporting a security problem privately.

## What is in this repository

| Path | What it is |
|---|---|
| [`core/`](core/README.md) | The core program, shared by all versions |
| [`linux/`](linux/README.md) | The Plasma widget and the installer |
| [`android/`](android/README.md) | The phone app and its widget |
| [`streamdeck/`](streamdeck/README.md) | The Next Class key for OpenDeck |
| `docs/` | Pictures, release notes, and the guide of the old Windows app |
| `todayclasses-sync` | For developing on several computers: moves changes between them through Git |
| `.github/workflows/` | Tests that GitHub runs after every change, and a weekly security check |
| [REBUILD.md](REBUILD.md) | What the app must do, the decisions and why, and what didn't work |

## Licence

MIT: you may use, change and share it freely, without any warranty. See [APP-LICENSE.txt](APP-LICENSE.txt).
`android/gradlew` and `android/gradle/wrapper/` are Gradle's own start files (Apache-2.0). The phone app lists the licences
of its libraries under *Settings > Licences*.
