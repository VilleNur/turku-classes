import QtCore
import QtQml
import QtQuick
import Qt.labs.folderlistmodel
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

PlasmoidItem {
    id: root

    readonly property var cfg: Plasmoid.configuration
    readonly property bool onDesktop: Plasmoid.formFactor === PlasmaCore.Types.Planar
                                      || Plasmoid.formFactor === PlasmaCore.Types.MediaCenter
    // In the tray, Plasma puts its own bar above the widget: an arrow, the title, buttons.
    readonly property bool inTray: Plasmoid.containment !== null && Plasmoid.containment.pluginName === "org.kde.plasma.systemtray"
    // On a panel, the pop-up has a bar of ours (PanelPopup).
    readonly property bool onPanel: !onDesktop && !inTray
    readonly property bool arrowThere: inTray && Tools.trayHidden(root) > 0
    readonly property bool arrowSwitches: arrowThere && cfg.arrow === "view"

    // Latest helper output and state.
    property var agenda: null
    property string errorText: ""
    property int running: 0
    readonly property bool busy: running > 0
    property real nowTs: Date.now() / 1000
    property real lastTick: Date.now() / 1000

    // The week view: its days, how many days from today they begin, and the time now in minutes.
    readonly property bool weekView: cfg.view === "week" || (cfg.view === "" && !onDesktop)
    property var schedule: null
    property int weekOffset: 0
    // Until the user goes to other days: from today, or from the next classes if these days have none (unless turned off).
    property bool weekAuto: true
    // Where that is. There is nothing to see before it.
    property int weekStart: 0
    readonly property string weekFrom: !weekAuto ? String(weekOffset) : cfg.weekNext ? "next" : "0"
    // Hidden classes too, to bring one back. Never for the countdown and reminders.
    property bool showHidden: false
    onShowHiddenChanged: poll(true)
    readonly property bool hasHidden: agenda !== null && (agenda.hidden || []).length > 0
    // The last one was brought back.
    onHasHiddenChanged: if (!hasHidden) showHidden = false
    readonly property real nowMinute: schedule && agenda ? schedule.now_min + (nowTs - agenda.now) / 60 : 0

    function showWeek(offset) {
        weekAuto = false;
        weekOffset = Math.max(weekStart, offset);
        poll(true);
    }
    function showWeekStart() {
        weekAuto = true;
        weekOffset = weekStart;
        poll(true);
    }

    // Days with unfinished classes: every calendar's, and only the user's own.
    readonly property var allDays: unfinished(agenda && agenda.days, nowTs)
    readonly property var ownDays: unfinished(agenda && agenda.mine_days, nowTs)

    function unfinished(days, now) {
        const out = [];
        for (const d of days || []) {
            const items = d.items.filter(i => i.end_ts > now).map(i => Object.assign({}, i, {
                ongoing: !i.all_day && i.start_ts <= now && now < i.end_ts
            }));
            if (items.length > 0)
                out.push({ heading: d.heading, label: d.label, date: d.date, daysAway: d.days_away, far: d.far === true, items: items });
        }
        return out;
    }
    readonly property var shownDays: {
        const days = allDays;
        if (cfg.days > 0)
            return days.slice(0, cfg.days);
        if (cfg.fitAll)
            return days;
        // Automatic: two teaching days, then more while they fit completely.
        const budget = Math.max(6, Math.floor(cfg.popupHeight / (2.3 * cfg.textScale / 100)));
        let rows = 0;
        const out = [];
        for (const d of days) {
            const need = d.items.length + 1;
            if (out.length >= 2 && rows + need > budget)
                break;
            rows += need;
            out.push(d);
        }
        return out;
    }
    // The countdown and tooltip are about the user's own classes.
    readonly property var upcoming: {
        const list = [];
        for (const d of ownDays)
            for (const i of d.items)
                if (!i.cancelled && !i.all_day)
                    list.push(i);
        list.sort((a, b) => (b.ongoing - a.ongoing) || (a.start_ts - b.start_ts));
        return list;
    }
    readonly property var nextItem: upcoming.length > 0 ? upcoming[0] : null
    readonly property bool onlyOthers: allDays.length > 0 && !allDays.some(d => d.items.some(i => i.mine))
    readonly property bool needsSetup: agenda !== null && !agenda.has_url && !agenda.has_courses
    readonly property string refreshError: agenda && agenda.status && agenda.status.last_error ? agenda.status.last_error : ""
    // Updated, but some of it couldn't be read.
    readonly property string warning: refreshError === "" && agenda && agenda.status && agenda.status.warning ? agenda.status.warning : ""

    // When it was last downloaded: "19:43" or "5.1. 09:03"
    readonly property string updatedAt: agenda && agenda.status && agenda.status.last_success ? Tools.when(agenda.status.last_success) : ""

    readonly property string countdownText: {
        if (!cfg.showBadge || !nextItem)
            return "";
        if (nextItem.ongoing)
            return i18nc("badge on the tray icon during a class", "NOW");
        const secs = nextItem.start_ts - nowTs;
        return secs <= cfg.badgeMinutes * 60 ? Tools.badge(secs) : "";
    }

    // Colors: headings and times use the accent; light/dark follows Plasma.
    readonly property bool darkTheme: Kirigami.ColorUtils.brightnessForColor(Kirigami.Theme.backgroundColor) === Kirigami.ColorUtils.Dark
    readonly property color accentColor: {
        const pick = (light, dark) => darkTheme ? dark : light;
        switch (cfg.accent) {
        case "clementine": return pick("#c2410c", "#fb923c");
        case "ocean": return pick("#1864ab", "#74c0fc");
        case "sage": return pick("#2f6f4f", "#8fd4a8");
        case "rose": return pick("#a61e4d", "#f78fb3");
        case "violet": return pick("#5f3dc4", "#b197fc");
        default: return darkTheme ? Kirigami.Theme.highlightColor : Qt.darker(Kirigami.Theme.highlightColor, 1.25);
        }
    }

    // Days a week or more ahead: a hue that differs from the chosen accent.
    readonly property color farColor: cfg.accent === "clementine" ? (darkTheme ? "#b197fc" : "#5f3dc4")
                                                                  : (darkTheme ? "#fbbf5d" : "#9a5b00")

    function tint(c, a) {
        return Qt.rgba(c.r, c.g, c.b, a);
    }

    // Room for the colour bars, only if some calendar has a colour.
    readonly property bool showBars: allDays.some(d => d.items.some(i => i.colours.length > 0))
    readonly property bool severalCalendars: agenda !== null && (agenda.calendars || []).length + (agenda.has_courses ? 1 : 0) > 1

    function dayOf(item) {
        for (const d of ownDays)
            if (d.items.indexOf(item) >= 0 || d.items.some(i => i.start_ts === item.start_ts && i.title === item.title))
                return d;
        return null;
    }

    // The course's name as the list, the title and the hover text show it. Everything else, such as hiding, needs the title.
    function nameOf(item) {
        return !cfg.showCodes && agenda && agenda.names && agenda.names[item.title] || item.title;
    }

    // "" today, "Friday " this week, "Friday 15.1. " from a week ahead.
    function dayPrefix(day) {
        if (!day || day.label === "Today")
            return "";
        return day.label + " " + (day.far ? Tools.shortDate(day.date) + " " : "");
    }

    Plasmoid.icon: Qt.resolvedUrl("../icons/todayclasses.svg")
    // While it is open, the title is the text in Plasma's bar. Otherwise it names the icon.
    Plasmoid.title: inTray && expanded ? barTitle : i18n("Vartti")
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    Plasmoid.backgroundHints: PlasmaCore.Types.DefaultBackground | PlasmaCore.Types.ConfigurableBackground

    switchWidth: Kirigami.Units.gridUnit * 10
    switchHeight: Kirigami.Units.gridUnit * 8
    // Only for the desktop: the system tray never opens a widget that asks for its icon here.
    preferredRepresentation: onDesktop ? fullRepresentation : null
    compactRepresentation: CompactRepresentation {}
    fullRepresentation: onPanel ? panelPopup : timetablePage
    Component { id: timetablePage; FullRepresentation {} }
    Component { id: panelPopup; PanelPopup {} }
    // The timetable itself, wherever it is.
    readonly property var page: !fullRepresentationItem ? null : fullRepresentationItem.page ? fullRepresentationItem.page : fullRepresentationItem
    // In the tray, the pin is Plasma's own.
    hideOnWindowDeactivate: !(onPanel && cfg.pin)

    // The title of the pop-up, and the first line of the hover text.
    readonly property string headline: {
        if (errorText)
            return i18n("Vartti");
        if (needsSetup)
            return i18n("Set up Vartti");
        if (!nextItem)
            return !agenda ? i18n("Vartti") : onlyOthers ? i18n("None of these classes are yours") : i18n("No upcoming classes");
        if (nextItem.ongoing)
            return i18n("Now: %1", Tools.plain(nameOf(nextItem)));
        const secs = nextItem.start_ts - nowTs;
        if (secs < 12 * 3600 && dayPrefix(dayOf(nextItem)) === "")
            return i18n("%1 %2", Tools.plain(nameOf(nextItem)), Tools.relative(secs));
        if (ownDays[0].far)
            return i18n("Next class %1", dayPrefix(dayOf(nextItem)).trim());
        return i18n("Next: %1", Tools.plain(nameOf(nextItem)));
    }
    // The same for Plasma's bar, which has room for one short line: the time comes first, as the end is cut.
    readonly property string barTitle: {
        if (errorText || needsSetup || !nextItem || nextItem.ongoing)
            return headline;
        const secs = nextItem.start_ts - nowTs;
        const day = dayPrefix(dayOf(nextItem));
        const when = secs < 12 * 3600 && day === "" ? Tools.relative(secs).replace(/^in /, "") : day + nextItem.start;
        return i18n("%1 · %2", when, nameOf(nextItem));
    }
    // Plasma shows no box at all when both texts are empty.
    toolTipMainText: !cfg.showTooltip ? "" : !nextItem && onlyOthers ? i18n("No upcoming classes of your own") : headline
    toolTipTextFormat: Text.StyledText
    toolTipSubText: {
        if (!cfg.showTooltip)
            return "";
        const failed = refreshError ? Tools.styled(i18n("Could not update: %1", refreshError)) : "";
        if (errorText)
            return Tools.styled(errorText);
        if (needsSetup)
            return i18n("Click to add your calendar link");
        if (!nextItem)
            return failed;
        const room = nextItem.room ? " · " + nextItem.room : "";
        let text;
        if (nextItem.ongoing)
            text = i18n("until %1", nextItem.end) + room;
        else {
            // The first line has the day of one that is a week or more ahead.
            text = (ownDays[0].far ? "" : dayPrefix(dayOf(nextItem))) + nextItem.start + "–" + nextItem.end + room;
        }
        text = Tools.styled(text);
        const day = dayOf(nextItem);
        if (day && day.far && !nextItem.ongoing) {
            const title = ownDays[0].far ? Tools.styled(nameOf(nextItem)) + "<br>" : "";
            text = title + "<font color=\"" + farColor + "\">" + text + " · " + i18n("in %1 days", day.daysAway) + "</font>";
        }
        if (upcoming.length > 1) {
            const n = upcoming[1];
            text += "<br>" + Tools.styled(i18n("Then: %1, %2", nameOf(n), dayPrefix(dayOf(n)).replace("Tomorrow", "tomorrow") + n.start));
        }
        if (failed)
            text += "<br><font color=\"" + Kirigami.Theme.neutralTextColor + "\">" + failed + "</font>";
        return text;
    }

    Runner {
        id: exec
    }

    function agendaArgs(offline) {
        const a = ["agenda", "--json", "--days", "5", "--schedule", String(cfg.weekDays), "--from", weekFrom];
        if (showHidden)
            a.push("--hidden");
        if (cfg.timezone && cfg.timezone.trim() !== "")
            a.push("--tz", cfg.timezone.trim());
        if (cfg.notifyEnabled && !offline)
            a.push("--notify", String(cfg.notifyMinutes));
        if (cfg.notifyChanges && !offline)
            a.push("--notify-changes");
        if (offline)
            a.push("--offline");
        return a;
    }

    // opened: the timetable was opened, and this is the 1st, 2nd… try.
    function poll(offline, opened) {
        running += 1;
        const from = weekFrom, hidden = showHidden;
        exec.run(agendaArgs(offline).concat(opened ? ["--opened"] : []), (code, out, err) => {
            running -= 1;
            if (hidden !== showHidden)
                return;   // the button was pressed meanwhile, so another answer is coming
            const r = Tools.parse(code, out, err);
            if (r.error) {
                errorText = r.error;
            } else {
                errorText = "";
                agenda = r.data;
                const s = r.data.schedule;
                if (s && schedule && s.today !== schedule.today && !weekAuto) {
                    weekAuto = true;   // a new day: begin again
                    poll(true);
                } else if (s && from === weekFrom) {
                    schedule = s;   // not the answer to an earlier page
                    weekOffset = s.from;
                    if (weekAuto)
                        weekStart = s.from;
                }
            }
            nowTs = Date.now() / 1000;
            if (opened && refreshError !== "" && expanded && opened < 4)
                openedAgain.plan(opened + 1);
        });
    }
    // Opened before the network was there, such as right after waking.
    Timer {
        id: openedAgain
        property int time: 0
        interval: 11 * 1000   // the program tries again after 10
        function plan(n) {
            time = n;
            restart();
        }
        onTriggered: if (root.expanded) root.poll(false, time)
    }

    // A change that the user makes to a class or course. done(error) gets "" when it worked.
    function act(args, done) {
        running += 1;
        exec.run(args, (code, out, err) => {
            running -= 1;
            const r = Tools.parse(code, out, err);
            done(r.error || "");
            poll(true);
        });
    }

    // Something to say about a refresh that isn't in the timetable's own status.
    signal refreshProblem(string text)

    // A middle-click on the icon, or the button on the desktop, where there is no pop-up whose opening does it.
    function refreshNow() {
        if (needsSetup)
            return;
        running += 1;
        checkRunning = true;
        checkShown.restart();
        exec.run(["refresh", "--json"], (code, out, err) => {
            running -= 1;
            checkRunning = false;
            const r = Tools.parse(code, out, err);
            const problem = r.error || r.data.course_error;
            if (problem)
                refreshProblem(problem.charAt(0).toUpperCase() + problem.slice(1) + ".");
            poll(false);
        });
    }

    // The icon is dim while this is so. Often it takes only 0.2 s, too short to be seen.
    property bool checkRunning: false
    readonly property bool checking: checkRunning || checkShown.running
    Timer {
        id: checkShown
        interval: 700
    }

    function switchView() {
        Plasmoid.configuration.view = weekView ? "list" : "week";
    }

    // Plasma's arrow does this when it is enabled, and otherwise opens the tray's drawer.
    readonly property bool pageOpen: page !== null && (page.openItem !== null || page.hiddenOpen)
    property PlasmaCore.Action backAction: PlasmaCore.Action {
        enabled: root.pageOpen || (root.arrowSwitches && root.agenda !== null)
        onTriggered: {
            if (root.pageOpen)
                root.page.closePage();
            else
                root.switchView();
        }
    }

    // In the right-click menu. Those with a high priority are also buttons in Plasma's bar.
    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            visible: root.inTray && root.agenda !== null && (root.hasHidden || root.showHidden)
            priority: PlasmaCore.Action.HighPriority
            text: root.showHidden ? i18n("Hidden shown (click to hide)") : i18n("Show hidden")
            icon.name: root.showHidden ? "view-visible-symbolic" : "view-hidden-symbolic"
            onTriggered: root.showHidden = !root.showHidden
        },
        PlasmaCore.Action {
            // Only with the pop-up open, as the list is in it.
            visible: root.inTray && root.expanded && root.agenda !== null && root.hasHidden
            priority: PlasmaCore.Action.HighPriority
            text: i18n("List everything hidden")
            icon.name: "view-list-details-symbolic"
            onTriggered: root.page.toggleHiddenList()
        },
        PlasmaCore.Action {
            visible: root.inTray && root.agenda !== null
            priority: root.arrowSwitches ? PlasmaCore.Action.LowPriority : PlasmaCore.Action.HighPriority
            text: root.weekView ? i18n("Show the list") : i18n("Show the week")
            icon.name: root.weekView ? "view-calendar-list" : "view-calendar-week"
            onTriggered: root.switchView()
        }
    ]

    // The helper decides when to download (every 15 min, 1 min after a failure).
    Timer {
        interval: 60 * 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.poll(false)
    }

    // Keeps NOW, countdowns and finished classes current, and notices waking from sleep.
    Timer {
        interval: 10 * 1000
        running: true
        repeat: true
        onTriggered: {
            const t = Date.now() / 1000;
            const slept = t - root.lastTick > 120;
            root.lastTick = t;
            root.nowTs = t;
            if (slept) {
                root.poll(true);   // "Tomorrow" may be today by now; don't wait for the download
                wakeDelay.restart();
            }
        }
    }
    Timer {
        id: wakeDelay
        interval: 8 * 1000   // give the network a moment after resume
        onTriggered: root.poll(false, 1)
    }

    onExpandedChanged: {
        if (!root.expanded) {
            root.weekAuto = true;
            root.showHidden = false;
        }
        root.poll(true);   // at once what is saved
        if (root.expanded)
            root.poll(false, 1);   // then what is new
    }

    // Whatever changes the program's files, such as another widget, the settings or a terminal,
    // shows here at once. The program has made the folders by the time it first answers.
    Instantiator {
        active: root.agenda !== null
        model: [
            { place: StandardPaths.GenericConfigLocation, file: "config.toml" },
            { place: StandardPaths.GenericDataLocation, file: "*.json" },
            { place: StandardPaths.GenericCacheLocation, file: "calendar.json" }
        ]
        delegate: FolderListModel {
            required property var modelData
            property bool seen: false
            folder: StandardPaths.writableLocation(modelData.place) + "/todayclasses"
            nameFilters: [modelData.file]
            showDirs: false
            onStatusChanged: {
                if (status !== FolderListModel.Ready)
                    return;
                if (seen)   // the first time is only the list being ready
                    changeDelay.restart();
                seen = true;
            }
        }
    }
    Timer {
        id: changeDelay
        interval: 200
        onTriggered: root.poll(true)
    }

    Connections {
        target: Plasmoid.configuration
        function onTimezoneChanged() { root.poll(true); }
        function onWeekDaysChanged() { root.poll(true); }
        function onWeekNextChanged() { root.weekAuto = true; root.poll(true); }
    }
}
