> The README of the original Windows app, kept because the Linux version was written from it. The Windows app itself is not in this repository, and nothing below applies to the current version. See the [main README](../README.md).

# TodayClasses v1.20

Extract the entire Windows ZIP into a permanent app folder. Quit the old app
and open TodayClasses/TodayClasses.exe. Keep the _internal folder beside the
executable; it contains the Python runtime and required libraries. You do not
need Python installed to run this bundle. Existing subscriptions, added courses,
visibility choices, themes, and size settings remain saved. If Start with Windows
is enabled, it follows the app automatically to its new folder on the next launch.

This release uses a folder package instead of a self-extracting single EXE.
The runtime files stay in _internal instead of being unpacked on every launch.
Defender remains enabled. This packaging change does not guarantee that an
antivirus detection is a false positive or that the new package will be accepted.

Single left-click on the tray icon opens the timetable. Right-click opens
Open timetable, Settings and Quit. The agenda is one continuous scroll area
with bold Today, Tomorrow, and weekday headings. Finished classes and empty days are hidden. The popup
shrinks vertically for short lists instead of reserving empty space.

Settings contains the subscription URL, time zone, days shown, size slider,
color theme, Start with Windows, manual refresh, Add course, and
Manage courses. There are no .ics-file controls or global course toggles.
All forms have Cancel buttons. Course visibility changes apply immediately;
Cancel in Manage courses closes the form without reversing those actions.

The default size is 100%, visually equal to 125% in versions 1.9 and earlier.
The former 150% default moves to this new 100% default on upgrade. Other saved
sizes convert to the new scale while preserving their visual size.
The slider ranges from 64% to 128%, preserving the previous physical limits,
and changes both maximum popup size
and text scale. Changes preview while Settings is open. Save remembers the
size and theme; Cancel restores the saved choices. Automatic day selection
shows the first two teaching days (scrolling if needed) and adds more when
their complete contents fit, up to five days.
Choose 1–5 teaching days explicitly; longer lists scroll together.
Empty or completed days do not count. The app follows upcoming calendar sessions, including those after longer gaps.
With 1 day selected, finished today advances to tomorrow or the next day
with classes. Headings remain Today, Tomorrow, or the actual weekday.
Light themes: Neutral, Ocean, Sage, and Rose.
Dark themes: Charcoal, Midnight, and Forest. Themes color the timetable popup.
Settings uses the standard light Windows controls.
Course links and pasted timetables are together in the Add course dialog.
Calendar titles and rooms decode HTML entities, including &amp; to &.

Added courses automatically delete after their final session. Use Delete in
Manage courses to remove a pasted or linked course manually. Subscription
courses with no unfinished sessions disappear locally; the source feed stays unchanged.

Manage courses includes every upcoming course title in the complete subscription feed,
not only classes in the displayed days, plus manually added courses. Hide/show
choices persist across refreshes. Subscription entries are grouped by event
title. A title change in the feed is treated as a different course.

Paste timetable: enter a course name and paste lines such as:
    tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium
Dates use day.month.year. Weekday labels are optional. Each line is a session.
The same course name replaces its prior pasted timetable, keeping visibility.

Add course link supports individual public UTU and Abo Akademi course links.
It follows UTU references to the Abo course timetable. Search-list links are
not supported. Choose the published offering, then Add. Course imports and
pasted dates are snapshots: update them manually when the timetable changes.
The subscription itself refreshes every 15 minutes. A failed refresh is retried
after one minute, and the timetable refreshes shortly after the laptop wakes.

## Run from source (when Smart App Control blocks the EXE)

Windows Smart App Control blocks unsigned programs such as TodayClasses.exe.
Python from python.org is signed, so the app can run through its pythonw.exe:

1. Install 64-bit Python 3.11 or newer from python.org (3.15 recommended).
2. Double-click install.bat in this source folder. It installs the libraries
   with "py -m pip" and starts the app with pythonw.exe (no console window).
3. In Settings, turn on Start with Windows. If it was already on for the EXE,
   it switches to the Python version automatically on this first start.

If install.bat itself is blocked, open a terminal in this folder and run the
same two steps by hand:
    py -3 -m pip install --user -r requirements.txt
    pyw -3 src\app.py

Quit the EXE version first; only one copy runs at a time. Saved settings and
courses are shared between the two versions on the same computer (they are
encrypted per Windows user, so copy courses by adding them again on another PC).

## Compile yourself

With 64-bit Python installed (3.15 is recommended; 3.11 or newer is required),
open a terminal in the extracted TodayClasses source folder and run:
    py build.py
(build.py installs requirements-build.txt, which adds PyInstaller to the
runtime libraries in requirements.txt.)

The script downloads dependencies from PyPI into .build/venv and builds
    dist/TodayClasses/TodayClasses.exe
    dist/TodayClasses/_internal/
It also creates dist/TodayClasses-v1.20-Windows-x64.zip for distribution.
Copy the whole TodayClasses folder to your permanent app location. The EXE
needs its _internal folder beside it. After moving the app, start it once from
the new folder; Start with Windows then updates its path automatically.

## Verification

The folder build succeeded. Package checks verify the external runtime,
embedded icon, and archive integrity. Native checks cover the shared agenda, bold
headings, hiding empty/finished days, shrinking blank space, slider preview
and Cancel rollback, subscription visibility, Cancel on each form, color preview and Cancel rollback, the unified Add course dialog, and up to
five days. HTML-encoded title and room checks passed. Calendar regression and pasted-date checks passed.
Windows DPAPI is unavailable in the execution sandbox, so persistence tests
used a test cipher; existing DPAPI storage was retained. Desktop appearance
and the normal packaged-app runtime still need your review.

Source license: src/APP-LICENSE.txt. Dependencies retain their own licenses.


The tray and executable use a clementine icon, with sizes from 16 to 256 pixels.
Editable icon artwork: src/clementine.svg.

Every heading includes its date: Today · 30.09.2026, Tomorrow · 01.10.2026,
Friday · 02.10.2026, and so on.
Maximum height has its own 100–300% slider, independent of the overall size.
The popup still shrinks for short agendas. Enable Fit all shown classes to
grow automatically to fit the selected teaching days, up to the usable screen
height. Scrolling remains available when the agenda is taller than the screen.
Height and fit changes preview immediately; Save remembers them and Cancel
restores the saved values. Automatic days includes up to five teaching days
when Fit all shown classes is enabled.

The slim package excludes library test fixtures and stores the complete tzdata
package in _internal/timezone-data.zip. Python reads time-zone files directly
from this archive. Keep the archive with the rest of _internal. It does not
unpack itself. Runtime package checks cover Helsinki, Stockholm, New York,
UTC, recurrence, metadata, and the clementine icon.

Refresh errors identify HTTP failures, certificate failures, timeouts, missing
runtime modules, and storage errors without including the subscription URL.
A cache-save failure no longer discards a successfully downloaded timetable.
Refresh status also appears in Settings. Import failures distinguish loading
from saving. Live packaged checks used public course and calendar endpoints;
no personal subscriptions or saved courses are included in the distribution.

Calendar and course downloads share one verified HTTPS client. It loads the
bundled Mozilla CA certificates from certifi and also Windows-trusted roots.
Certificate and hostname verification remain required. The bundle contains
public CA certificates only, not personal certificates or subscription links.
Keep _internal/certifi/cacert.pem with the rest of the runtime files.

Class times (including ALL DAY and NOW) stand out by color only, close to the
theme's heading color; they are not bold or italic. Course titles and rooms
remain regular. Class gaps are shorter than day gaps.

Space between classes is a slider in pixels (1-16, suggested 1-8, default 2,
at 100% size). A second slider sets the extra space before each new day (0-12 px,
default +2), added on top of the class spacing. Changes preview in
Settings; Save remembers them and Cancel restores the saved value. Earlier
Compact / Comfortable / Roomy choices convert to 2 / 5 / 9.

If saved settings or a course file can no longer be decrypted, it is kept with a
.bad extension instead of being overwritten, and Settings says so.
