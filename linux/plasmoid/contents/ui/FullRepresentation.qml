import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

ColumnLayout {
    id: full

    readonly property real zoom: root.cfg.textScale / 100
    readonly property real maxPopupHeight: root.cfg.fitAll
        ? Screen.desktopAvailableHeight * 0.85
        : Kirigami.Units.gridUnit * root.cfg.popupHeight
    HiddenToggle {
        // Beside the layout and not in it, to cover all of it.
        parent: full.parent
        anchors.fill: parent
        z: 1
        onToggled: {
            if (root.hasHidden || root.showHidden)
                root.showHidden = !root.showHidden;
            else if (full.ready)
                full.say(i18n("Nothing is hidden."), null);
        }
    }

    // The class whose details are open, and its day.
    property var openItem: null
    property var openDay: null
    // The list of everything hidden is open.
    property bool hiddenOpen: false
    readonly property bool timetable: ready && !openItem && !hiddenOpen
    readonly property bool ready: !root.errorText && !root.needsSetup && root.agenda !== null
    readonly property alias week: weekView
    readonly property bool showWeek: timetable && root.weekView
    // On the desktop the week has only one row above it, when there is room for its dates, its notice and all the buttons.
    readonly property bool oneRow: root.onDesktop && root.weekView && ready && width >= Kirigami.Units.gridUnit * (14 + 16 * zoom)
    readonly property bool showList: timetable && !root.weekView && root.shownDays.length > 0
    readonly property real timetableHeight: ready && root.weekView ? weekView.wantedHeight
        : ready && root.shownDays.length > 0 ? agendaColumn.implicitHeight : Math.max(Kirigami.Units.gridUnit * 9, messageHeight)
    // A message in place of the timetable, with its icon and button.
    readonly property real messageHeight: {
        const shown = [cannotRun, addFirst, noClasses].find(m => m.visible);
        return shown ? shown.implicitHeight + Kirigami.Units.gridUnit * 2 : 0;
    }
    // A page in place of the timetable can make the pop-up higher, but not lower: it would jump away from the mouse.
    readonly property real bodyHeight: Math.max(timetableHeight, details.visible ? details.wantedHeight : hiddenList.visible ? hiddenList.wantedHeight : 0)

    function closePage() {
        openItem = null;
        hiddenOpen = false;
    }
    function toggleHiddenList() {
        openItem = null;
        hiddenOpen = !hiddenOpen;
    }
    function open(item, day) {
        openDay = day;
        openItem = item;
    }

    // What was just done, and what was hidden, for Undo
    property string message: ""
    property var hiddenLast: null
    function say(text, hidden) {
        message = text;
        hiddenLast = hidden;
        messageTime.restart();
    }
    function mark(item, on) {
        root.act([on ? "mark" : "unmark", "--at", String(item.start_ts), "--json", "--", item.title], error => {
            if (error)
                say(error, null);
            else if (openItem && openItem.title === item.title && openItem.start_ts === item.start_ts)
                openItem = Object.assign({}, openItem, { important: on });
        });
    }
    // what: { title, start } is one class, { title, ids } the course in each calendar that has the class.
    function setHidden(what, hide) {
        const course = what.ids !== undefined;
        const [id, ...rest] = what.ids || [];
        root.act([hide ? "hide" : "show", ...(course ? ["--calendar", id] : ["--at", String(what.start)]), "--json", "--", what.title], error => {
            const all = course ? { title: what.title, ids: what.all || what.ids } : what;
            if (error) {
                say(error, null);
            } else if (rest.length > 0) {
                setHidden({ title: what.title, ids: rest, all: all.ids }, hide);
            } else if (hide) {
                openItem = null;
                say(course ? i18n("Hidden, the whole course: %1", what.title) : i18n("Hidden, only this class: %1", what.title), all);
            } else {
                message = "";
                if (openItem && openItem.title === what.title) {
                    const now = Object.assign({}, openItem, course ? { course_hidden: false } : { class_hidden: false });
                    now.hidden = now.course_hidden || now.class_hidden;
                    openItem = now;
                }
            }
        });
    }
    Timer {
        id: messageTime
        interval: 20 * 1000
        onTriggered: full.message = ""
    }

    Connections {
        target: root
        function onExpandedChanged() {
            if (!root.expanded) {
                full.openItem = null;
                full.hiddenOpen = false;
                full.message = "";
            }
        }
        function onRefreshProblem(text) { full.say(text, null); }
        // The eye shows them in the timetable, so not behind the list of them.
        function onShowHiddenChanged() { full.hiddenOpen = false; }
        function onWeekViewChanged() {
            full.openItem = null;
            full.hiddenOpen = false;
        }
        // The last one was brought back.
        function onHasHiddenChanged() { if (!root.hasHidden) full.hiddenOpen = false; }
    }

    spacing: Kirigami.Units.smallSpacing

    Layout.minimumWidth: Kirigami.Units.gridUnit * 14
    Layout.preferredWidth: Kirigami.Units.gridUnit * (root.weekView ? 32 : 20) * Math.max(0.85, zoom)
    Layout.minimumHeight: Kirigami.Units.gridUnit * 7
    // The popup shrinks for short lists and scrolls when taller than the limit.
    Layout.preferredHeight: root.onDesktop
        ? Kirigami.Units.gridUnit * 22
        : Math.min(maxPopupHeight, (header.visible ? header.implicitHeight + spacing : 0) + bodyHeight + Kirigami.Units.smallSpacing)
    Layout.maximumHeight: root.onDesktop ? Number.POSITIVE_INFINITY : maxPopupHeight

    TextMetrics {
        id: timeMetrics
        font.pointSize: Kirigami.Theme.defaultFont.pointSize * full.zoom
        text: "00:00–00:00"
    }
    TextMetrics {
        id: allDayMetrics
        font: timeMetrics.font
        text: i18n("ALL DAY")
    }

    RowLayout {
        id: header
        // In the tray and on a panel, the bar above has the title and the buttons, and only a problem is told here.
        visible: root.onDesktop || root.refreshError !== "" || root.warning !== ""
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            RowLayout {
                visible: root.onDesktop
                spacing: Kirigami.Units.largeSpacing

                PlasmaComponents3.Label {
                    Layout.leftMargin: Kirigami.Units.smallSpacing
                    visible: full.oneRow && full.showWeek
                    text: weekView.dates
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * full.zoom * 1.1
                    color: root.weekOffset > 0 ? root.farColor : Kirigami.Theme.textColor
                }
                PlasmaComponents3.Label {
                    // How far the first class is says more than its name, which is right below.
                    readonly property string notice: full.oneRow && full.showWeek ? weekView.notice : ""
                    Layout.fillWidth: true
                    // In the week, its notice already says how far the next class is.
                    text: full.oneRow ? notice || root.barTitle : (root.weekView && root.nextItem && root.ownDays[0].far ? i18n("Next: %1", root.nameOf(root.nextItem)) : root.headline)
                    textFormat: Text.PlainText
                    font.bold: true
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * full.zoom * 1.1
                    color: notice ? root.farColor : Kirigami.Theme.textColor
                    elide: Text.ElideRight
                }
            }
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                visible: text !== ""
                text: {
                    if (root.busy && !root.agenda)
                        return i18n("Loading…");
                    if (root.refreshError)
                        return i18n("Could not update: %1", root.refreshError);
                    if (root.warning)
                        return root.warning + ".";
                    // In one row it is in the hover text of the refresh button.
                    return root.updatedAt && !full.oneRow ? i18n("Updated %1", root.updatedAt) : "";
                }
                textFormat: Text.PlainText
                color: root.refreshError || root.warning ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.disabledTextColor
                font.pointSize: Kirigami.Theme.smallFont.pointSize * full.zoom
                elide: Text.ElideRight
                wrapMode: root.refreshError || root.warning ? Text.Wrap : Text.NoWrap
                maximumLineCount: 3
            }
        }

        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: full.oneRow && full.showWeek && weekView.canJumpBack
            icon.name: "go-jump-today"
            onClicked: root.showWeekStart()
            display: QQC2.AbstractButton.IconOnly
            text: weekView.jumpText
            PlasmaComponents3.ToolTip.text: text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        WeekArrows {
            Layout.alignment: Qt.AlignTop
            visible: full.oneRow && full.showWeek
            week: weekView
        }

        // Only there when something is hidden.
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: root.onDesktop && full.ready && (root.hasHidden || root.showHidden)
            icon.name: root.showHidden ? "view-visible-symbolic" : "view-hidden-symbolic"
            checkable: true
            checked: root.showHidden
            onToggled: root.showHidden = checked
            display: QQC2.AbstractButton.IconOnly
            text: i18n("Show hidden")
            PlasmaComponents3.ToolTip.text: root.cfg.ctrlClick
                ? (root.showHidden ? i18n("Hidden shown (click or Ctrl+Click anywhere to hide)") : i18n("Show hidden (click or Ctrl+Click anywhere)"))
                : (root.showHidden ? i18n("Hidden shown (click to hide)") : text)
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: root.onDesktop && full.ready && root.hasHidden
            icon.name: "view-list-details-symbolic"
            checkable: true
            checked: full.hiddenOpen
            onToggled: {
                full.openItem = null;
                full.hiddenOpen = checked;
            }
            display: QQC2.AbstractButton.IconOnly
            text: i18n("List everything hidden")
            PlasmaComponents3.ToolTip.text: text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: root.onDesktop && full.ready
            icon.name: root.weekView ? "view-calendar-list" : "view-calendar-week"
            onClicked: root.switchView()
            display: QQC2.AbstractButton.IconOnly
            text: root.weekView ? i18n("Show the list") : i18n("Show the week")
            PlasmaComponents3.ToolTip.text: text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: root.onDesktop
            icon.name: "view-refresh"
            enabled: !root.busy && !root.needsSetup
            onClicked: root.refreshNow()
            display: QQC2.AbstractButton.IconOnly
            text: i18n("Refresh timetable")
            PlasmaComponents3.ToolTip.text: full.oneRow && root.updatedAt ? text + "\n" + i18n("Updated %1", root.updatedAt) : text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }

    Kirigami.Separator {
        Layout.fillWidth: true
        visible: header.visible && (full.showList || full.showWeek || full.openItem !== null || full.hiddenOpen)
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true

        PlasmaComponents3.BusyIndicator {
            anchors.centerIn: parent
            visible: root.agenda === null && !root.errorText
            running: visible
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 2
            id: cannotRun
            visible: root.errorText !== ""
            iconName: "dialog-warning"
            text: i18n("Vartti cannot run")
            explanation: Tools.plain(root.errorText)
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 2
            id: addFirst
            visible: !root.errorText && root.needsSetup
            iconName: "view-calendar-day"
            text: i18n("Add your timetable")
            explanation: i18n("Paste your calendar link in the settings, or add courses from the study guide of the University of Turku or Åbo Akademi.")
            helpfulAction: QQC2.Action {
                icon.name: "configure"
                text: i18n("Open settings…")
                onTriggered: Plasmoid.internalAction("configure").trigger()
            }
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 2
            id: noClasses
            visible: full.timetable && !root.weekView && root.shownDays.length === 0
            iconName: "checkmark"
            text: i18n("No upcoming classes")
            explanation: root.refreshError ? "" : i18n("Enjoy the free time.")
        }

        WeekView {
            id: weekView
            anchors.fill: parent
            visible: full.showWeek
            zoom: full.zoom
            navInBar: root.onPanel || full.oneRow
            onOpened: (item, day) => full.open(item, day)
        }

        ClassDetails {
            id: details
            anchors.fill: parent
            visible: full.ready && full.openItem !== null
            item: full.openItem
            day: full.openDay
            zoom: full.zoom
            onClosed: full.openItem = null
            onMarkAsked: on => full.mark(item, on)
            onHideAsked: (wholeCourse, on) => full.setHidden(wholeCourse ? { title: item.title, ids: item.calendar_ids } : { title: item.title, start: item.start_ts }, on)
        }

        HiddenList {
            id: hiddenList
            anchors.fill: parent
            visible: full.ready && full.hiddenOpen
            entries: root.agenda ? root.agenda.hidden || [] : []
            zoom: full.zoom
            onClosed: full.hiddenOpen = false
            onShowAsked: entry => full.setHidden(entry.course ? { title: entry.title, ids: entry.calendar_ids } : { title: entry.title, start: entry.start_ts }, false)
        }

        PlasmaComponents3.ScrollView {
            id: scroll
            anchors.fill: parent
            visible: full.showList
            contentWidth: availableWidth
            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

            ColumnLayout {
                id: agendaColumn
                width: scroll.availableWidth
                spacing: 0

                Repeater {
                    model: root.shownDays

                    delegate: ColumnLayout {
                        id: dayBlock
                        required property var modelData
                        required property int index

                        Layout.fillWidth: true
                        Layout.topMargin: index > 0 ? Math.round((root.cfg.daySpacing + root.cfg.classSpacing) * full.zoom) : 0
                        spacing: 0

                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: dayBlock.modelData.heading
                            font.bold: true
                            font.pointSize: Kirigami.Theme.defaultFont.pointSize * full.zoom * 1.05
                            color: dayBlock.modelData.far ? root.farColor : root.accentColor
                            elide: Text.ElideRight
                        }

                        Repeater {
                            model: dayBlock.modelData.items
                            delegate: ClassRow {
                                required property var modelData
                                required property int index
                                // Only between classes: the heading belongs close to its first one.
                                Layout.topMargin: index > 0 ? Math.round(root.cfg.classSpacing * full.zoom) : 0
                                item: modelData
                                first: index === 0
                                far: dayBlock.modelData.far
                                onOpened: full.open(item, dayBlock.modelData)
                                zoom: full.zoom
                                timeWidth: Math.max(timeMetrics.advanceWidth, allDayMetrics.advanceWidth) + Kirigami.Units.smallSpacing
                            }
                        }
                    }
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: full.message !== ""
        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: full.message
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
        }
        PlasmaComponents3.Button {
            visible: full.hiddenLast !== null
            icon.name: "edit-undo-symbolic"
            text: i18n("Undo")
            onClicked: full.setHidden(full.hiddenLast, false)
        }
    }
}
