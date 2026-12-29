# Reporting a security problem

If the problem could put someone's calendar link, timetable or device at risk, report it privately:
[**Report a vulnerability**](https://github.com/VilleNur/turku-classes/security/advisories/new). Only you and the owner of this project
can read it. Tell which version you use, what happens and how to repeat it. For other bugs, open an
[ordinary issue](CONTRIBUTING.md).

**Never include your calendar link,** not even in a private report. Anyone who has it can read your timetable. Make up a small
calendar that shows the problem, or only name the school. Leave out names, student numbers and pictures of your timetable too.

This is a one-person hobby project, so there is no promised time for an answer. Only the newest version gets fixes.

## If your calendar link got out

Make a new link in your school's timetable service, if it lets you, and put it in Turku Classes. Only that makes the old
one useless.

## What the app keeps, and where

| | Linux | Android |
|---|---|---|
| Calendar links, names and colours | `~/.config/todayclasses/` | In the app's own storage |
| Hidden and added courses, hidden classes, classes marked as important | `~/.local/share/todayclasses/` | The same |
| Downloaded timetables, recent changes, reminders already sent | `~/.cache/todayclasses/` | The same |

- **Protection:** on Linux only your own user can open the files. On Android other apps can't, and the app is left out of
  Android's cloud backup. The files are not encrypted, so someone who can use your account or unlocked device can read them.
- **Network:** the app contacts only the addresses of your calendars, and the study guides `opas.peppi.utu.fi` and
  `studiehandboken.abo.fi` for courses you add from them. Always over HTTPS: a link that begins with `http://` or `webcal://` is changed, and a
  server can't send the app on to an unprotected address. There is no server, account or tracking of our own.
- **Removing a calendar** also deletes its timetable, its hidden courses and its notices from the device.
- **Removing the app:** on Android everything goes with it. On Linux use `linux/uninstall.sh --purge`; without `--purge` the settings
  stay.
- **Copying to another device:** the code under *Other devices* has your hidden and added courses, and the names of your calendars
  and their servers, but never a link. On Linux, a copy of `~/.config/todayclasses` and `~/.local/share/todayclasses` is a full backup. It has your links, so
  keep it as safe as a password.
