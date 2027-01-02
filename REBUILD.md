# Rebuilding Vartti

What a new version must do and why, so it can be written again from scratch. `core/README.md`, `linux/README.md`, `android/README.md` and `streamdeck/README.md` describe the current ones.

## Goal

See the next classes at a glance: in the tray, on the desktop, on the phone's home screen and on a Stream Deck key. The timetable comes from the calendar links of the user's schools. Until 2026-12-28 this was called TodayClasses, and until 2026-12-31 Turku Classes.

It began as a Windows app (Python). Its source is lost. The Linux version was written again from its README, which is now `docs/windows-1.20.md`. That worked because the README described every feature, so keep these files that good.

## Must have

- Finished classes and empty days are hidden; *Today*, *Tomorrow*, then weekdays. The next class is found even after a long break.
- A class a week or more ahead shows its date, how many days away it is, and another color. A bare *Friday* looked like this week's when it was in three weeks.
- A tray icon with a countdown, *NOW* during class, and a reminder 10 minutes before (once, even with several widgets). The phone reminds too, also when asleep.
- A notice when a class is moved, added, cancelled, removed or gets another room. Not for hidden courses, and not for classes that only come into view because the 200 days move on.
- A week that begins from today, as well as the list (Linux). Days without classes and today's finished classes are in it.
- On a Stream Deck: the next class with a pulse before it starts, and the orange logo when there is nothing to show.
- Up to five calendars, each with a name, a colour and "My classes". Others' classes are only shown. A link is saved only after it has worked.
- Courses can be hidden. Added courses come from a UTU or Åbo Akademi study guide link, or a pasted timetable, and disappear after the last session.
- A failed download never removes the timetable that is already there. A calendar without its last line (`END:VCALENDAR`) counts as failed; an empty one is believed after a day or a manual refresh. Errors never show the link: it is private.
- When only some entries of a calendar can't be read, the rest is updated, the lost classes keep their old times and a warning is shown. They are not "removed".
- Removing or replacing a calendar removes everything that came from it: classes, notices and reminders.
- Repeating, skipped and moved classes, Windows time zone names and the change to summer time are all handled.

## Decisions

| Decision | Why |
|---|---|
| One Rust program does the timetable; widgets only show its answer | One fix helps every computer, the phone and the Stream Deck. Nothing stays running |
| The calendar links are set in Vartti only | Other tools read from it |
| The visible name is Vartti, without a school's name or logo (2026-12-31; before, Turku Classes since 3.0, and TodayClasses until 2026-12-28) | Asked for: *vartti* is the quarter of an hour after which classes begin here, so it says something and has some character. It explains nothing to those who don't know Finnish, so a line about it is always near. It is for students of three schools and must not look official. The GitHub page is `vartti` since 3.7.0, and GitHub forwards the old address, so never make a new repository called `turku-classes`. Obtainium follows that, or offers to update the address (read in its code, 2026-12-31). Otherwise only the visible name changed: the command `todayclasses`, the folders and the ids `fi.todayclasses` and `dev.deckplugins.nextclass` stay, or every device would lose its settings |
| Several calendars, coloured by calendar and not by course (3.0) | For studying at two schools, or following a partner's timetable. Colours for single courses would be too much to set up |
| One box, "My classes", and not a separate "Notify" (3.0) | It decides reminders, countdown, tooltip and the key together. Of the four combinations of two boxes only two are common. "Notify" can be added later without changing anyone's settings |
| Hidden courses belong to a calendar (3.0) | Hiding your own Chemistry must not hide a partner's |
| Settings from version 2 are read as they are and saved in the new form | The one link becomes the first calendar. Going back to version 2 needs the link again |
| Turku AMK course pages can't be added | Its study guide has a browser check. Don't try to get around it; a calendar link or pasting works |
| The week is a second view of the same widget, not a widget of its own (3.2, 2026-12-29) | One thing to install and set up. Each copy remembers its view, so two copies on the desktop show both |
| The week begins from today, not from Monday (3.2) | Asked for. On a Thursday, a calendar week is mostly over |
| A free weekend is a thin line, and a weekend day with a class is always a whole day (3.2) | Asked for. Hiding must never hide a class |
| Columns only when each day gets about 70 px, otherwise rows (3.2) | The tray's pop-up is 432 px wide for every tray icon, and columns must fit there with a free weekend |
| The program gives the days of the week view, with minutes from midnight (3.2) | The time zone can be another than the computer's, so the widget must not work out days or times itself |
| Important classes are marked by hand, one class at a time (3.2) | Asked for. Finding exams by words like "exam" would miss some. The mark is kept by course and start, and moves along when a change is found, because calendars don't have reliable ids |
| `Alt`+click on a class marks it as important, and again removes the mark; only on the computer (2027-01-02) | Asked for: quicker than through the details. A reminder the day before an important class was suggested at the same time and not wanted. The hover text of the button in the details tells about the click |
| A changed class has a dot, and what changed is in its details (3.2) | A new course gets no dots: all of its classes would have one |
| A hidden course is forgotten after 7 days without classes to come | Otherwise old names stay for ever, where nobody can see them. A week is enough for a timetable that is being changed, and one forgotten too early only shows up again. The time begins at an update that worked, and only one that worked can end it, so a server problem forgets nothing. A hidden course that was added separately is forgotten when it is gone |
| Hiding one class or the whole course asks nothing, but has Undo (3.2) | Quicker than a question. The eye button shows hidden classes faintly, so that one can be brought back where it was hidden, and a list beside it has them all. Ctrl+click anywhere does the same, asked for, with a setting to turn it off; the button is there because nobody would find that alone. Hidden classes never count for the countdown and reminders, also while they are shown |
| One version number in `core/Cargo.toml` for the program, the widget and the phone app (3.0) | A release is one thing to number. The key has its own |
| Course links use the study guides' public JSON interface | Exact start, end and room, instead of reading web page text |
| Linked courses are checked again every three hours (`LINK_RECHECK`, 2026-12-31; before, twice a day) | Moved sessions update by themselves; the Windows version couldn't. A check takes a fraction of a second, and 8 a day per course is little for the study guide |
| *Refresh* checks linked courses too (2026-12-31) | With a calendar it skipped them, and counted only the calendar's classes. At most once a minute (`LINK_SOONEST`), to spare the study guide |
| Opening the pop-up or the phone app looks for changes, and the pop-up, the right-click menu and the settings have no *Refresh* (2026-12-31) | Asked for: the button was hardly needed. What is saved shows at once, and new data comes a moment later. A calendar is downloaded if over a minute old, a linked course if over 15 minutes (`agenda --opened`). Opening is not a refresh by hand: an empty calendar is still believed only after a day. After a failure, opening tries again sooner (a calendar after 10 seconds, a course after a minute), and the open pop-up does it by itself up to three times: right after waking, the network isn't there yet |
| Middle-click on the icon still refreshes by hand, and the desktop widget keeps its button (2026-12-31) | Asked to keep the middle-click. The desktop widget is always open, so nothing opens it |
| The program is in `core/`, beside the things that show its answers (since 2026-12-28) | It was in `linux/`, which looked as if the phone and the key had their own. A Windows version would use it too |
| The phone app runs the same Rust program | No second timetable code to keep right |
| On the phone, a tap opens the details of a class in a sheet from below (3.3) | The same marks and hiding as on the computer, without filling the list with buttons |
| The phone's week has days below each other when upright, and columns with hours when there is room (3.3) | Seven columns on an upright phone are too narrow for a course name. The rule is the width of a day, so a few days, a tablet or a phone on its side get columns |
| A phone on its side shows the week, and the earlier view again when upright; can be turned off (3.3.1) | The list only gets wider on its side, which looked like the app didn't turn. The button still shows the list there, until the phone is upright again. Not on tablets, which have room for either |
| On a phone on its side the week's bar has everything in one row: the dates, *Next class in 10 days* and the time of the update, without the app's name; a day and its date are on one line (2027-01-01) | Asked for: the top took almost half of the screen. An ordinary day now fits without scrolling. When there is no room for all, a problem is shown instead of the notice. Android's own status bar stays, for its clock |
| The week's notice says only *Next class in 10 days*, and a free weekend at the end has no lines, on the computer and the phone (2027-01-01) | The dates are right beside the notice, and it took two lines. Two lines at the edge looked like a scrollbar. Between other days they stay |
| In the week, a word longer than its box is broken before a syllable, with a hyphen, if possible before a common last word such as *menetelmä*, on the computer and the phone (`wholeWords` and `breakPoint` in `tools.js` and `Week.kt`, 2027-01-01) | A long name lost its end, or had only its comma on the next line. Names up to a sixth smaller looked uneven beside the others, so only 5%. Breaking at the last possible place gave "Tutkimusmene-telmät", and Android's own hyphens were in wrong places too. The computer uses soft hyphens; Android breaks no lines at them, so there it is a hyphen and a new line. |
| A day with classes at the same time has a wider column (1.5 for two, 2 for more), taken first from days without classes; in such a box the name gets up to 15% smaller, and then the lines of the time and of a room that would be cut (`columnWidths` and `narrowName` in `tools.js`, `widths` and `narrowName` in `Week.kt`, 2027-01-01) | Asked for: "Statistics" was "Sta- / tis…". Smaller text alone wasn't enough with seven days. At 1.6 and 2.2, and without the narrower empty days, the names of the other days were cut instead. Weeks where nothing overlaps are as before. With three at the same time, a very long name can still be cut |
| On a panel, the week's dates and arrows are in the pop-up's top bar, and there *Next class in 10 days* takes the place of the next class; its coloured band is gone (2027-01-01) | Asked for: two rows more for the schedule. The first class is right below, so its name was there twice. In the tray the bar is Plasma's own, so there all this is in one row above the days |
| On the desktop, the week has the same single row, with the dates, the notice or the title of the panel, the arrows and the buttons (`oneRow` in `FullRepresentation.qml`, 2027-01-02) | Asked for: the title repeated the class right below it. A narrow widget (under about 30 grid units) has no room for all that and keeps two rows |
| On the desktop, the title is the panel's, and *Updated* is in the hover text of the refresh button, in the list and the week (2027-01-02) | Asked for: *Next class Wednesday 13.1.* repeated the heading right below it, and *Updated* took a row. A failed update still gets a line |
| A day and its date are on one line when all of them fit, and the number of the week is above the hours, on the computer and the phone (2027-01-01) | Asked for. ISO numbers, as in Finnish calendars. A new week in the middle has its number beside its Monday, if it fits. When the days are below each other, it is beside the date |
| A tap on a reminder opens the details of its class (2027-01-01) | The room and the description are what one looks for then. Notices of changes only open the app, as a removed class has no details |
| A date has its year only when it is another one than now, on the computer, the phone and in the terminal (`short_date`, `longDate`, 2027-01-01) | Asked for: in the same year it says nothing. In December, a class in January has it. Short dates, such as in the week view and the title, never have one |
| A swipe in the phone's week shows later days, up to the last class; the program gives each page | Swiping past the last class would only show empty weeks. An empty page has a button to the next class |
| The week opens on the next classes when its days have none, with a band in the colour of later days; can be turned off (2026-12-31) | Asked for: the button to them was one press too many in a holiday. The colour and the band are there so that nobody takes it for this week. The program finds the days (`--from next`), so the computer and the phone follow one rule. |
| When the week opened on later days, the back arrow and the button stop there, on the computer and the phone. The button is there only from two steps ahead, and says *Back to 11.1.* and not *Today* (2026-12-31) | *Today* led to an empty page whose only button went back again. With *always begin from today* the empty page is still the first. One step ahead, the button only repeated the arrow, and *Next class* sounded like going forward (asked about) |
| The week's arrows are on the right (2026-12-31) | On the left they were right below the arrow in Plasma's bar, which does something else |
| The first class of a day has no space above it in the list (`first` in `ClassRow.qml`, 2026-12-31) | Asked for: with both spacing settings at their lowest there was still a gap under the heading, from the row's own space for its highlight. The phone has cards, so its list stays as it is |
| `mine_days` has only classes that take place at a time, not all-day or cancelled ones (3.8.1, 2027-01-02) | It has at most five days. An exam week of five all-day entries filled them, so the title, the countdown and the key said that there was no next class. The list still shows those entries |
| The computer's reminders leave out the course code, as the phone's do (3.8.1) | Notices of changes keep the full name, also on the phone |
| Course codes are left out of the boxes of the week view, unless two courses would then look the same (2026-12-31) | They took half of a narrow box. The details keep them, and since the same day the list, the title and the hover text leave them out too (asked for), with an option to show them. The phone app does the same without an option: its list, home screen widget, reminders and week have the short name, only the details and the settings the full one. Hiding and marking still use the full title (`names` in the answer). The program does it (`names.rs`), for the computer and the phone; the key has the same rule of its own |
| The hover text can be turned off (2026-12-31) | Asked for: the box covers other things, and a click shows more. Both texts are empty then, and Plasma shows no box for that when the mouse comes over the icon. (`showToolTip()` in a test does show an empty one, so test with real mouse movements) |
| In the tray, the title and the buttons are in Plasma's own bar, and the widget has none (2026-12-31) | Asked for: two bars and two refresh buttons. Plasma shows `Plasmoid.title` there, and actions with `HighPriority` as buttons. The time comes first in the title, as a long course name is cut. *Updated* was in the refresh button's hover text and went with it, as opening updates; a failed update still gets a line. The desktop and a panel have no such bar and keep ours |
| The usual place is a panel, and the tray doesn't add the widget by itself (`EnabledByDefault: false`) (2026-12-31) | Asked for, like the battery widget: the bar and the size are ours. The tray still works for those who turn it on |
| On a panel the pop-up has a bar of its own (`PanelPopup.qml`) with a settings button and a pin, a title that gets smaller before it is cut, and always the size that fits (2026-12-31) | Plasma saves the last size and uses it after a restart, but the list and the week need different ones. Smallest and largest size are the same, so it can't be dragged larger; *Maximum height* and *Text size* are in the settings |
| The arrow in Plasma's bar switches between list and week, and can be set to open the drawer (2026-12-31) | Asked for: it saves a button. The tray calls `backAction` of the widget when it is enabled. The arrow is missing when no icons are hidden (`trayHidden`), so the button comes back then. Its look and name, *Go Back*, are Plasma's |
| A click hides the hover box at once (`hideHoverBox`, 2026-12-31) | Asked for: Plasma keeps it for 0.2 s and fades it, over the pop-up that just opened. `hideImmediately` belongs to an item of Plasma's around the widget, so the parents are searched for it; if a later Plasma lacks it, the box only stays as before |
| A class or the hidden list can make the pop-up higher, never lower (`bodyHeight`, 2026-12-31) | With one class in the list, its details had no room at all. Lower would move the pop-up away from the mouse |
| The pop-up is as high as its message when there is no timetable (`messageHeight`, 2026-12-31) | At first start, the icon was over the title bar, and the button to the settings was cut off |
| The pop-up's title has the time and the name also when the class is a week or more ahead (2026-12-31) | *Next class Monday 11.1.* repeated the band right below it |
| The icon is dim for at least 0.7 s after a middle-click (`checking`, 2026-12-31) | Nothing showed that the click did anything, and a message would be too much |
| The countdown on the icon has only whole hours that are left (2026-12-31) | It was rounded, so 1 h 30 min was "2h" and could make one late |
| Dates are 11.1. and not 11.01. everywhere (2026-12-31) | The key and the texts differed. What is pasted may have either |
| Errors are in plain words, without the system's own text (`network_error` in `store.rs`) (2026-12-31) | "failed to lookup address information" told nothing. An error that isn't known still shows its text |
| A refresh by hand without a calendar checks the linked courses again (2026-12-31) | The button did nothing and said nothing. Since the same day also with a calendar: it was left out as slower, but took 0.2 s with two courses |
| The phone's home screen widget says *Updated 28.12.* when the timetable is over a day old (2026-12-31) | It has no other place for a failed update. Not sooner: a phone is often without a network for hours |
| Hours between classes that are free on all days shown are a narrow band with its hours in it; can be turned off (2026-12-31) | Asked for: 12–14 is often free all week, and without it the other hours are about 20% taller. Not only a line like the weekends: 11 followed by 14 would make two classes look back to back. Two hours or more, as one saves little and makes the times harder to compare. A click opens them until the pop-up is closed or other days are shown |
| On the phone, the pages after an empty first one begin from the first day with classes (2026-12-31) | Pages of 7 days from today would have that Monday in the middle, and empty pages before it |
| The phone's list with hidden classes is asked for separately (`loadWithHidden`) | The home screen widget and the reminders share the normal timetable, so a hidden class can never get into them |
| The code for other devices carries important marks and hidden classes too, but not those of calendars that are only shown (3.3) | The devices can be made the same. Whose calendar is shown is each device's own matter |
| The code for other devices is compressed, and codes from before 3.4 are not read (3.4) | Asked for: two added courses with 58 classes made 5,300 characters, now about 700. Each room is written once and each class as the time since the one before, then zlib and base64. The course link alone would be a bit shorter still, but would need the network and could fail. flate2 and base64 came with ureq already |
| Changes are found by comparing downloads, without the calendar's own ids | A class that disappears and one of the same course within 7 days counts as moved. Simple, and works for course pages too |
| Settings pages: Timetable (calendars, courses, time zone), Appearance, Notifications (2.2; one page for calendars and courses since 3.4) | Each option is where its effect is. Icon and pop-up options are hidden on the desktop widget, which has neither. Same wording style as the battery widget: sentence case, British spelling, "class" not "session" |
| The phone's settings begin with calendars, then courses with the buttons that add one (2026-12-31) | *Add course* was near the top and the list almost at the bottom, so an added course was not seen where it was added. The same order as on the computer |
| The same words on the computer and the phone (3.4) | Classes are "to come", things are "removed" and not deleted, and courses besides the calendars are "added separately", by "Course link" or "Paste timetable". Their colour and *My classes* are in the list of courses, as they are in no calendar. A new option should use these words too |
| The time zone is chosen from a list of places (3.4) | Hours from UTC would be wrong after the clocks change, and a typed name could be misspelt. One typed in an earlier version stays in the list |
| No setting for where the program is (removed in 3.4) | The widget looks in `~/.local/bin`, `~/.cargo/bin` and the usual folders, which is where it is installed |
| Each widget watches the program's files with a `FolderListModel` and reads them again after a change (3.4) | A counter in the widget's settings told only the widget whose settings were open, so the others showed a new course up to a minute later. This also notices the terminal. The program creates its folders when it starts, as a folder that isn't there can't be watched |
| The Stream Deck key lives here, not with the other Stream Deck plugins (since 2026-12-28) | It is useless without Vartti, and reads its JSON and watches its files, so both can change in one commit. Not a repository of its own or a submodule: more to clone and update for one key |
| The key gets its core (`deck-sdk`) from the public `Ville-opendeck-plugins`, in one exact version (since 2026-12-30) | No second copy to keep right, and nobody has to clone that repository next to this one. A change to the core reaches the key only when `rev` in `streamdeck/Cargo.toml` is changed, so it can't break the key by surprise. Only a computer that builds the key needs it: `linux/install.sh` and `todayclasses-sync` leave the key alone |
| The key shows a short course name, and nothing twice (1.1, 2026-12-28) | Asked for. A full name with its code made the text small, and the start was on two lines. Two courses that would look the same keep more of their names |
| The day and time are on the key's top line, the date only from 7 days ahead and then without the end (1.2, 2026-12-28) | Asked for: the key is a reminder, and the widget has the details. Weekday, date and both times together would be about 12 px |
| The key has no settings for what the countdown looks like, the font or a frame colour (removed in 1.3, 2026-12-28). When the countdown begins can be chosen again, at most 3 hours before (1.6) | A countdown to next week said "169h 15m", start and end alone hid the day, the font choices looked the same or too wide, and the reminder colours covered the frame |
| A room is cut at its first comma, or at " - " after a code (`core/src/rooms.rs`) | Turku AMK writes "EDU_K1022 - Uuden energian laboratorio - EduCity". The University of Turku writes the short form first ("Edu2, Luentosali Edu2"), but some of its calendars have "QUA XVII - Quantum luentosali XVII - Quantum", so capital letters first and three parts count too (2026-12-31). Checked with 144 room texts from its study guide; a long first part without the number stays whole |
| The key shows the time and room large, a press shows that whole day, and holding it the next day with classes (1.6, 2026-12-31) | Asked for: the room and time are what one looks for. Going back needs no hold, because a second press and 20 seconds do it, and the timetable refreshes by itself. All of it can be chosen, also the views of 1.5 |
| A dial keeps its own setting for holding (`hold`, a key has `keyHold`) (1.6) | It has no days to show, and turning it already goes through the classes |
| The key's menu hides what does nothing on that key or dial (1.6) | It was one long list, where colours and *Highlight* could be chosen without any effect |
| The key's reminder colours have the same shades and names as the frames of Ville's other deck plugins: Mint, Sky, Lilac, Amber, White; only Coral is its own (1.7, 2027-01-02) | Asked for. Older saved shades are changed when they are read (`shared_colour`). It still has no font or frame setting |
| The key's progress bar is inside the frame, above its bottom edge (1.7) | At the very edge the frame covered it, in the same colour, so it could not be seen. A test checks the frame and the text above it |
| Lists of times in the key's menu are in order, and the usual one is marked `selected` (1.7) | The usual one was first, so the list went 20, 5, 10, 30 |
| The key has no field for the calendar link | Two places to set it would only confuse |
| Hidden and added courses travel as a code to copy, not by automatic sync | No account or server, and it is rarely needed |
| A new signing key for the phone app (3.1, 2026-12-28) | A key made only for this app, kept outside the repository. From 3.1 on it must stay the same, or updates stop working |
| `file://` links stay, but only ordinary files of up to 32 MB (3.1) | The tests use them, and so can someone with a downloaded calendar |
| The widget gives a link to the program in a private file that is deleted at once (3.1) | Plasma can only start a command line, and those can be read by every program |
| `http://` links are changed to `https://` (3.1) | The link is like a password and would travel in the open |
| The Stream Deck key uses jiff instead of chrono (2026-12-30) | chrono is no longer maintained, and the key only needs the day of a moment. Both gave the same day for every quarter of an hour from 2024 to 2035 in nine time zones |
| chrono, chrono-tz and rrule stay for now in the shared program (looked at on 2026-12-28 and 2026-12-30) | chrono and chrono-tz are no longer maintained (RUSTSEC-2026-0543 and -0555), but have no known holes. The likely successor is jiff. rrule needs chrono, so repeating classes, the part with the most difficult cases, would have to be replaced or written by hand too. Move when a hole is found, when Finland's clock rules change (they are built in chrono-tz), or when a repeat library for jiff has proven itself: `occur` (with a guide for moving from rrule) and `jiff-rrule` were only weeks old in December 2026, and rrule has an open request for jiff (#147). Compare old and new over many made-up repeats before switching |
| Dependabot only warns, and there is no Gradle verification file | Its updates come as pull requests, which are switched off. Its alerts, CodeQL and a weekly check of the Rust libraries tell about problems. The verification file is thousands of lines to renew with every update, and the versions are already exact |
| The code is not in rustfmt's style | It was written with long lines. Changing it all would hide the real changes in the history |

## What did not work

- **Getting the old source back from the Windows program:** its compiled Python was too new for the tools. Its texts still showed which addresses it used.
- **Moving the old settings:** Windows had encrypted them. Enter the link and courses again.
- **UTU courses taught by Åbo Akademi:** UTU's page has no times. Follow its link to the other guide.
- **Two icons in the bottom bar:** until 3.5 the tray added the widget by itself. Turn it off in the tray's settings when it is on the panel.
- **`preferredRepresentation: compactRepresentation` in the tray:** the system tray opens only widgets that leave it empty, so clicking the icon did nothing (until 3.2). A pop-up tested with `plasmawindowed` doesn't show this. It takes a real tray, for example `plasmashell` in `kwin_wayland --virtual` with its own `HOME`, `XDG_RUNTIME_DIR` and `dbus-run-session`. It needs `kactivitymanagerd` running first, and `QT_FORCE_STDERR_LOGGING=1` to show messages; `spectacle -b -n -f -o` takes pictures there with `KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1`.
- **Refreshing the key the moment the computer wakes up:** the network takes about 4 seconds, and after a failed download Vartti waits a minute, so the key showed a red "!" for 1 to 2 minutes. Wait 8 seconds, and show a failure only when it lasts: the widget can also try too early.
- **Cutting course names on the key by the number of letters:** wide letters still went over both edges. Measure the width. Shrinking a name until everything fits doesn't work either: one long Finnish word made it 12 px, too small for the deck. Keep at least 14 px and break the word, in two pieces rather than three.
- **Adding to the key's picture at its first `</svg>`:** the logo has one of its own, so the red "!" ended up inside it and couldn't be seen. Use the last one.
- **Taking every release of the dial as a press:** a turn while it was pressed also jumped back to the first class. OpenDeck says `pressed: false` with every turn, so the plugin itself must remember that the dial was turned.

- **Limiting only the number of repeats:** rrule counts just the dates inside the wanted time, so "every second since 2000" still ran for minutes. Limit the steps and the time too.
- **Waiting for a program after reading its output:** a program that hangs never gets to the waiting. Read in another thread and stop the program when the time is up.
- **A `TapHandler` for Ctrl+click:** it worked when the widget was tested alone, but on the desktop a scroll area took the click first, so only the header reacted. A `MouseArea` on top, which refuses everything but Ctrl+clicks, works. Test clicks inside a real Plasma desktop.
- **Trusting that a built app says nothing about its builder:** the phone app held 223 paths with the builder's user name. `android/build.sh` now replaces them, and stops if the home folder is still found.

- **The panel pop-up's height as a plain binding:** Plasma resizes the window at once, which changes the width and so the height again ("Binding loop"). It is set a moment later with `Qt.callLater`.
- **Updating the widget with `kpackagetool6 -u`:** Plasma takes it out of the tray and forgets its settings there, and adds it again only when it is on by default. `install.sh` replaces the files itself, and Plasma sees them after a restart.
- **Trusting the panel pop-up's size when it opens:** what changed while it was closed is laid out only then, and the window kept its old size, with empty space or a scrollbar. `PanelPopup` checks it for half a second after opening and after each change.
- **An own window from the tray, without Plasma's bar:** a test with `AppletPopup` worked (2026-12-31), but the settings button, the pin and the same look as other tray icons would be lost. Not built.

## Not done

Tapping a room to see it on a map. Own events beside the classes, such as a meeting with classmates: maybe later. Left out on purpose: month calendar, homework and exam lists; the app answers "what is next?".

## How to check a rebuild

1. `cargo test` in `core/`, `qmltestrunner -input linux/tests` and `android/build.sh check`; `tests/fixtures/sample.ics` has the difficult cases. The widget also runs without Plasma: `plasmawindowed` in `dbus-run-session` with `QT_QPA_PLATFORM=offscreen` and another `HOME`. GitHub runs the tests after every push (`.github/workflows/`).
2. Use `TODAYCLASSES_HOME` for a test folder, so the real courses aren't touched.
3. Compare a real week with the university's own calendar.
4. Import a UTU course and one that Åbo Akademi teaches.
5. Disconnect the network: the old timetable must stay, with a clear message.
6. A made-up calendar file: refresh, move, cancel and add classes in it, refresh again and look at `todayclasses changes`. The same change in a calendar without "My classes" must stay quiet.
7. Phone, with the test app (`android/build.sh test`): a reminder with the screen off. The widget changes when a class starts or ends, and at midnight.
   Without a phone, the screens also run on the computer with Robolectric in a copy of `android/`: set `nativeLibraryDir` to a folder with the computer's own build of the program, named `libtodayclasses.so`. The widget's list needs an `AppWidgetHostView`, or it stays empty.
8. Stream Deck: `cargo test` in `streamdeck/`, then `streamdeck/install.sh`. The key shows the same class as the widget. Turning and pressing the dial must be tried by hand. After changing the JSON or the file names in `core/`, check the key too.

The calendar link, the courses and the key that signs the phone app are not in this repository: back them up separately. With another key, the phone app must be removed first, which deletes its settings.

## Updating another computer

`todayclasses-sync push` on the computer with the change (commit it first), then `todayclasses-sync pull` on the other,
which must be a Git clone: it fetches, rebuilds and reinstalls. Both show the commits and ask first, never force, and
stop when both computers have changes the other lacks.

Until 2026-12-28 it copied the source through a cloud drive. That could overwrite newer changes, left out the phone app and
the script itself, and kept no history. It rebuilds instead of sending the finished program, so there is nothing to
release and both computers always run what is in the source.
