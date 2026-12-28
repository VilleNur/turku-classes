import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasma5support as P5Support
import "code/tools.js" as Tools

PlasmoidItem {
    id: root

    readonly property var cfg: Plasmoid.configuration
    readonly property bool onDesktop: Plasmoid.formFactor === PlasmaCore.Types.Planar
                                      || Plasmoid.formFactor === PlasmaCore.Types.MediaCenter

    // Latest helper output and state.
    property var agenda: null
    property string errorText: ""
    property bool busy: false
    property real nowTs: Date.now() / 1000
    property real lastTick: Date.now() / 1000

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
    readonly property bool needsSetup: agenda !== null && !agenda.has_url && !agenda.has_courses
    readonly property string refreshError: agenda && agenda.status && agenda.status.last_error ? agenda.status.last_error : ""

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

    // "" today, "Friday " this week, "Friday 15.01. " from a week ahead.
    function dayPrefix(day) {
        if (!day || day.label === "Today")
            return "";
        return day.label + " " + (day.far ? Tools.shortDate(day.date) + " " : "");
    }

    Plasmoid.icon: Qt.resolvedUrl("../icons/todayclasses.svg")
    Plasmoid.title: i18n("Turku Classes")
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    Plasmoid.backgroundHints: PlasmaCore.Types.DefaultBackground | PlasmaCore.Types.ConfigurableBackground

    switchWidth: Kirigami.Units.gridUnit * 10
    switchHeight: Kirigami.Units.gridUnit * 8
    preferredRepresentation: onDesktop ? fullRepresentation : compactRepresentation
    compactRepresentation: CompactRepresentation {}
    fullRepresentation: FullRepresentation {}

    toolTipMainText: {
        if (errorText)
            return i18n("Turku Classes");
        if (needsSetup)
            return i18n("Set up Turku Classes");
        if (!nextItem)
            return !agenda ? i18n("Turku Classes") : allDays.length > 0 ? i18n("No classes of your own ahead") : i18n("No upcoming classes");
        if (nextItem.ongoing)
            return i18n("Now: %1", nextItem.title);
        const secs = nextItem.start_ts - nowTs;
        if (secs < 12 * 3600 && dayPrefix(dayOf(nextItem)) === "")
            return i18n("%1 %2", nextItem.title, Tools.relative(secs));
        if (ownDays[0].far)
            return i18n("No classes until %1", dayPrefix(dayOf(nextItem)).trim());
        return i18n("Next: %1", nextItem.title);
    }
    toolTipTextFormat: Text.StyledText
    toolTipSubText: {
        if (errorText)
            return Tools.styled(errorText);
        if (needsSetup)
            return i18n("Click to add your calendar link");
        if (!nextItem)
            return refreshError ? Tools.styled(i18n("Could not update: %1", refreshError)) : "";
        const room = nextItem.room ? " · " + nextItem.room : "";
        let text;
        if (nextItem.ongoing)
            text = i18n("until %1", nextItem.end) + room;
        else {
            text = dayPrefix(dayOf(nextItem)) + nextItem.start + "–" + nextItem.end + room;
        }
        text = Tools.styled(text);
        const day = dayOf(nextItem);
        if (day && day.far && !nextItem.ongoing) {
            const title = ownDays[0].far ? Tools.styled(nextItem.title) + "<br>" : "";
            text = title + "<font color=\"" + farColor + "\">" + text + " · " + i18n("in %1 days", day.daysAway) + "</font>";
        }
        if (upcoming.length > 1) {
            const n = upcoming[1];
            text += "<br>" + Tools.styled(i18n("Then: %1, %2", n.title, dayPrefix(dayOf(n)) + n.start));
        }
        return text;
    }

    // Runs the helper program without blocking Plasma.
    P5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        property var callbacks: ({})
        onNewData: (source, data) => {
            const cb = callbacks[source];
            delete callbacks[source];
            disconnectSource(source);
            if (cb)
                cb(data["exit code"], data["stdout"], data["stderr"]);
        }
        function run(args, cb) {
            const c = Tools.command(root.cfg.command, args);
            callbacks[c] = cb;
            connectSource(c);
        }
    }

    function agendaArgs(offline) {
        const a = ["agenda", "--json", "--days", "5"];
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

    function poll(offline) {
        busy = true;
        exec.run(agendaArgs(offline), (code, out, err) => {
            busy = false;
            const r = Tools.parse(code, out, err);
            if (r.error) {
                errorText = r.error;
            } else {
                errorText = "";
                agenda = r.data;
            }
            nowTs = Date.now() / 1000;
        });
    }

    function refreshNow() {
        busy = true;
        exec.run(["refresh", "--json"], () => poll(false));
    }

    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: i18n("Refresh timetable")
            icon.name: "view-refresh"
            onTriggered: root.refreshNow()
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
        onTriggered: root.poll(false)
    }

    onExpandedChanged: if (root.expanded) root.poll(true)

    Connections {
        target: Plasmoid.configuration
        function onCoursesRevisionChanged() { root.poll(true); }
        function onTimezoneChanged() { root.poll(true); }
    }
}
