# Vartti for Linux (KDE Plasma 6)

Your upcoming classes from your calendar links, in the system tray, on the
desktop, and in the terminal. This is a rewrite of the [Windows app (v1.20)](../docs/windows-1.20.md) in two parts:

- **`todayclasses`**: a small Rust program (in [core/](../core/README.md), shared with the phone app). It downloads the calendars,
  expands repeating classes, keeps an offline copy and sends reminders. It runs
  for about a millisecond when asked and then exits; nothing stays in the background.
- **The Vartti Plasma widget** (`plasmoid/`), written in QML. It works in the
  system tray, on a panel or on the desktop. It uses your Plasma theme, accent
  color and light/dark mode.

## Install

```bash
sudo pacman -S --needed git rust gcc   # once; Rust 1.89 or newer and a C compiler
./install.sh             # builds and installs for your user; no root needed
```

Then:

- **Panel:** right-click the panel, choose *Add or Manage Widgets* and drag Vartti to its place, for example beside the
  clock. If it isn't in the list, log out and in, or run `systemctl --user restart plasma-plasmashell`.
- **Tray, instead of the panel:** open System Tray Settings, go to Entries and set Vartti to *Always shown*. The panel is
  the usual place, as the pop-up there fits the timetable. In the tray, all icons share one size and Plasma's own bar.
- **Desktop:** right-click the desktop, choose *Add or Manage Widgets* and pick Vartti.
  You can use it on the panel and on the desktop at the same time.
- **Set up:** right-click the widget and choose *Configure*, or press the settings button at the top of the panel's pop-up. Paste the
  calendar link and click *Save link*. It is tried first, and saved only if it works. Or from a terminal:
  `todayclasses set-url`, which asks for the link

`./uninstall.sh` removes everything. `./uninstall.sh --purge` also deletes your
link, cache and hidden-course list.

## Using it

- **Left-click** the icon to open the timetable. Opening it also looks for changes, so there is no refresh button; the desktop widget
  has one, as it is always open. **Middle-click** the icon to refresh without opening. The icon is dim for a moment.
- **The pin** at the top keeps the pop-up open while you use other windows.
- **List or week:** a button at the top changes between the next classes and a week. In the tray, the arrow at the top left does it, and
  from a class or the list of everything hidden it goes back. Plasma shows that arrow only when some tray icons are hidden, and otherwise
  there is a button. Under *Appearance* the arrow can open the hidden icons instead, as in other tray widgets. Each widget remembers its own choice; the
  panel and the tray begin with the week, the desktop with the list. To see both at once, add the widget to the desktop twice.
- **Click a class** to see its room, full address and description, such as the teacher. The texts can be copied. From there you can also:
  - **Mark as important,** for example an exam. It gets a ★ and stands out in the week and the list. The mark follows the class if
    it is moved. `Alt`+click on a class in the list or the week does the same without opening it, and again removes the mark.
  - **Hide this class,** only that one, or **Hide the whole course.** *Undo* is there for a while. To bring something back later,
    press the eye at the top, which is there when something is hidden, or `Ctrl`+click anywhere in the widget. Hidden classes are then
    shown faintly. Click one to show it again. The button next to the eye
    lists everything hidden, also further ahead, with *Show again* for each. Settings > Timetable has the same, and Settings > Appearance can turn
    `Ctrl`+click off. A hidden class stays hidden if it is moved.
- **An orange dot** is on a class that was moved, added, cancelled or got another room in the last week. Its details tell what
  changed. Only for *My classes*.
- **Hover** over the icon to see the current or next class, its room, and the class after it, and why the last update failed if it did.
  Under *Appearance* this box can be turned off.
- **Badge** on the icon: a countdown (`25m`) once the next class is within an
  hour, and `NOW` during a class. Set under *Appearance*, not in the desktop widget's settings.
- **Reminders:** a desktop notification 10 minutes before each class (adjustable). One that could not be shown is tried again a minute later.
  With the widget both on the panel and on the desktop, you still get only one. They are shown with `notify-send`, which is in
  the package `libnotify` (on Debian and Ubuntu `libnotify-bin`). Plasma usually has it already, and `install.sh` tells if not.
- **Timetable changes:** a notification when a class is moved, added, cancelled, removed or gets another
  room. Hidden courses stay quiet. `todayclasses changes` lists the last week. Both are set under *Notifications*, in each widget's own settings.
- **Classes in progress** get a highlight and a progress bar. Cancelled
  classes are struck through. 
- **Course codes** are left out, unless two courses would then look the same. The details of a class have them, and *Appearance* can show
  them in the list, the title and the hover text too.
- **Rooms** are shown in short: *Edu2* for *Edu2, Luentosali Edu2*, and *EDU_K1022 +1* for two rooms.
- **Courses** (in Settings > Timetable): untick a course to hide it from the agenda, tooltip and reminders. Only in that calendar: the
  same course in a partner's calendar stays. A hidden course is forgotten when it has had no classes to come for 7 days.

### The week

The week begins from today and moves on every day, so it always shows what is ahead. When these days have no classes, it opens
on the next days that have, and says how far they are: *Next class in 11 days*. The dates and day names of later days have another
colour too. Above the hours is the number of the week, such as *W2*. A new week in the middle has its number beside its Monday, if it
fits. Classes at the same time are side by side, and their day is wider than the others. Set under *Appearance*:

- **Days:** 1 to 7, weekends included.
- **When they have no classes:** open on the next classes (usual), or always begin from today.
- **Weekend days without classes:** a thin line between other days (none at the end), like other days, or hidden. A Saturday or Sunday with a class is always shown.
- **Free hours between classes:** two hours or more that are free on all the days shown are a narrow band, *12–14 · no classes*,
  so that the classes get more room. Click it to open those hours, and again to condense them. Or like other hours.

The arrows go to later days and back. In the pop-up of a panel, and in a wide widget on the desktop, they are in the top bar with the dates, and elsewhere above the days. From two steps ahead, a button beside them goes straight back to the first ones: **Today**, or
**Back to 11.1.** when the week opened on later days. Days without classes tell when the next one is, with a button that goes there.
Today's finished classes stay, but fainter, and a red line shows the time now. The days are columns, or below each other
in a narrow widget: make it wider for columns. The tray's pop-up can be made larger by dragging its edge, but its size is shared by all tray icons.

### Several calendars

Settings > Timetable > **Add calendar…**, up to five. Each has a name, a colour and a box for *My classes*:

- **Colour:** a bar beside its classes. A class that is in two calendars is shown once, with both colours.
- **My classes:** reminders, change notices, the countdown and the tooltip use only these calendars. The others are just
  shown, in lighter text.
- **Courses added separately** are the ones you added with *Add course*. They have the same two choices, above them in the list of courses, for example for courses you could take but haven't decided on.

If one calendar can't be updated, the others still are, and the message says which one failed.

### Adding courses besides the calendars

Settings > Timetable > **Add course…** offers two ways. Every Vartti widget shows the course at once:

- **Course link:** paste a course page from the
  [University of Turku](https://opas.peppi.utu.fi) or [Åbo Akademi](https://studiehandboken.abo.fi) study guide
  and click *Find*. Choose the one you attend (code, dates, classes and teachers are shown),
  optionally give it a shorter name, then click *Add*. Unlike 1.20, linked courses are re-checked
  against the study guide every three hours and when you open the timetable, so moved classes update by themselves. If a page has
  no class times but links to the same course at the other university, that link is followed.
  Search and list pages do not work; open the course itself.
- **Paste timetable:** a course name and one class per line, e.g.
  `tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium`. Dates are day.month.year;
  a weekday in front, `klo`, `8.15` and en dashes are all fine. If a line can't be read, the
  error names it. Pasting again under the same name replaces the earlier timetable and keeps
  whether it is hidden.

Added courses are removed after their last class. Remove one sooner
with the red ✕ in the Courses list. If the last study guide check of a linked course
failed, the list says why under its name; the saved times stay.

### The same courses on another device

The calendar link gives every device the same timetable, but added courses, hidden ones and important marks are kept on each one.
Settings > Timetable > **Other devices** copies them as a code to paste on the other computer or phone (there:
Settings > Other devices). Added courses are added or updated, and hidden courses, hidden classes and important marks become the same
(for *My classes*). Courses that only the receiving device has stay. The code never contains the calendar link. Both devices need
version 3.4 or later: the code became much shorter then, and older ones are not read. In a terminal:
`todayclasses export | ssh other-pc todayclasses import`

### Terminal

```text
todayclasses              today and the next teaching day
todayclasses --days 5     up to five teaching days
todayclasses next         one line, e.g. "in 25 min 10:15 Linear Algebra · AUR-C104"
todayclasses courses      all courses; hide/show <TITLE> to toggle
todayclasses status       the calendars with their ids, last update and last error
todayclasses add-calendar --name Partner --colour violet --mine no      (asks for the link)
todayclasses set-calendar 2 --name "Turku AMK"      (--link - asks for a new link; the id added means your added courses)
todayclasses remove-calendar 2
todayclasses refresh      download now

todayclasses offerings 'https://opas.peppi.utu.fi/en/course/KIEN2318/100113'
todayclasses add-link  'https://opas.peppi.utu.fi/en/course/KIEN2318/100113' --offering KIEN2318-3028
todayclasses paste "Lab work" < timetable.txt      (or type the lines, then Ctrl+D)
todayclasses added        added courses, with their ids
todayclasses remove <ID or NAME>
todayclasses changes      what changed during the last week
todayclasses mark "Exam" --at 1798960500      mark a class as important; unmark removes it (--at: its start_ts in agenda --json).
                          hide and show take --at too, for one class
todayclasses export       code with added courses and what is hidden or important; import reads it
```

The calendar link is asked for and not written in the command, because commands stay in the shell's history. If a course name begins
with `--`, put `--` before it: `todayclasses hide -- "--name"`.

For example, add `todayclasses` to `~/.config/fish/config.fish` inside `if status is-interactive`
to see your day whenever a terminal opens.

## Behaviour carried over from 1.20

- Finished classes and empty days are hidden. Headings show *Today · 15.12.*,
  *Tomorrow · …*, then the weekday. Days a week or more ahead also say how far they are
  (*Friday · 15.1.2027 · in 19 days*) in another color, and when nothing comes before them
  the widget says *Next class Friday 15.1.*
- Days shown can be **Automatic** or 1–5. Automatic shows the first two teaching
  days, then adds more as long as they fit completely. Later classes are found
  even after long breaks (up to 200 days ahead).
- The popup shrinks for short lists and scrolls when taller than its limit.
  *Fit all classes* lets it grow up to the height of the screen.
- The calendars refresh every 15 minutes, and when you open the timetable if they are over a minute old. Courses added by link are
  checked every three hours, and on opening if the last check is over 15 minutes old. A failed refresh is retried after
  one minute, or 10 seconds when you have just opened the timetable. A failed check of a course is retried after an hour, or when you open the
  timetable, and the timetable refreshes shortly after the laptop wakes.
  A failed download never discards the timetable you already have. If some entries of a
  calendar can't be read, the others are updated and an orange line says that something may be missing. A calendar that
  was cut off counts as failed. One that suddenly has no classes is believed after
  a day, or at once when you refresh by hand.
- A refresh by hand also checks the courses added by link again.
- Error messages say what went wrong (HTTP status, offline, certificate, timeout,
  or a web page instead of a calendar) and never include your link.
- Titles and rooms decode HTML entities (`&amp;` → `&`).
- The appearance settings match the old ones: text size, space between classes,
  extra space between days, pop-up height, and highlight colors
  (System, Clementine, Ocean, Sage, Rose, Violet).

### Moving from Windows

The Windows version's settings and added courses were encrypted to your
Windows account and cannot be read here. Enter the calendar link again,
and add your courses again.

## Files

| Path | What |
| --- | --- |
| `~/.config/todayclasses/config.toml` | calendar links with their names and colours, readable only by you (mode 600); optional `timezone = "Europe/Helsinki"` |
| `~/.local/share/todayclasses/hidden.json` | hidden course titles of each calendar (mode 600) |
| `~/.local/share/todayclasses/important.json` | classes marked as important (mode 600) |
| `~/.local/share/todayclasses/hidden-classes.json` | single hidden classes (mode 600) |
| `~/.local/share/todayclasses/added.json` | linked and pasted courses (mode 600) |
| `~/.cache/todayclasses/` | downloaded timetables, refresh status, changes of the last week, reminders already sent (mode 600) |

Removing or replacing a calendar also deletes its saved timetable and notices. More about privacy, removing and backups:
[SECURITY.md](../SECURITY.md).

## Development

`plasmawindowed fi.todayclasses` shows the widget in a window, and `qmltestrunner -input tests` tests the week's calculations. The program, its tests and how to try it with made-up data
are in [core/](../core/README.md).
