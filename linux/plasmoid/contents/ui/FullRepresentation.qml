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
    HiddenToggle {}

    // The class whose details are open, and its day.
    property var openItem: null
    property var openDay: null
    readonly property bool ready: !root.errorText && !root.needsSetup && root.agenda !== null
    readonly property bool showWeek: ready && root.weekView && !openItem
    readonly property bool showList: ready && !root.weekView && !openItem && root.shownDays.length > 0
    readonly property real bodyHeight: ready && root.weekView ? weekView.wantedHeight
        : ready && root.shownDays.length > 0 ? agendaColumn.implicitHeight : Kirigami.Units.gridUnit * 9

    function open(item, day) {
        openDay = day;
        openItem = item;
    }

    // What was just done, and the hidden course that can be brought back: { title, ids }
    property string message: ""
    property var hiddenCourse: null
    function say(text, course) {
        message = text;
        hiddenCourse = course;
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
    // The course in each calendar that the class is in.
    function setHidden(course, hide) {
        const [id, ...rest] = course.ids;
        root.act([hide ? "hide" : "show", "--calendar", id, "--json", "--", course.title], error => {
            if (error) {
                say(error, null);
            } else if (rest.length > 0) {
                setHidden({ title: course.title, ids: rest, all: course.all || course.ids }, hide);
            } else if (hide) {
                openItem = null;
                say(i18n("Hidden: %1", course.title), { title: course.title, ids: course.all || course.ids });
            } else {
                message = "";
                if (openItem && openItem.title === course.title)
                    openItem = Object.assign({}, openItem, { hidden: false });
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
                full.message = "";
            }
        }
        function onWeekViewChanged() { full.openItem = null; }
    }

    spacing: Kirigami.Units.smallSpacing

    Layout.minimumWidth: Kirigami.Units.gridUnit * 14
    Layout.preferredWidth: Kirigami.Units.gridUnit * (root.weekView ? 32 : 20) * Math.max(0.85, zoom)
    Layout.minimumHeight: Kirigami.Units.gridUnit * 7
    // The popup shrinks for short lists and scrolls when taller than the limit.
    Layout.preferredHeight: root.onDesktop
        ? Kirigami.Units.gridUnit * 22
        : Math.min(maxPopupHeight, header.implicitHeight + spacing + bodyHeight + Kirigami.Units.smallSpacing)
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
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: root.toolTipMainText
                textFormat: Text.PlainText
                font.bold: true
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * full.zoom * 1.1
                elide: Text.ElideRight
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
                    const st = root.agenda && root.agenda.status;
                    if (st && st.last_success)
                        return i18n("Updated %1", Tools.when(st.last_success));
                    return "";
                }
                textFormat: Text.PlainText
                color: root.refreshError || root.warning ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.disabledTextColor
                font.pointSize: Kirigami.Theme.smallFont.pointSize * full.zoom
                elide: Text.ElideRight
                wrapMode: root.refreshError || root.warning ? Text.Wrap : Text.NoWrap
                maximumLineCount: 3
            }
        }

        // Only there when something is hidden.
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: full.ready && (root.hasHidden || root.showHidden)
            icon.name: root.showHidden ? "view-visible-symbolic" : "view-hidden-symbolic"
            checkable: true
            checked: root.showHidden
            onToggled: root.showHidden = checked
            display: QQC2.AbstractButton.IconOnly
            text: i18n("Show hidden courses")
            PlasmaComponents3.ToolTip.text: text + "\n" + i18n("Or Ctrl+click anywhere in the widget")
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            visible: full.ready
            icon.name: root.weekView ? "view-calendar-list" : "view-calendar-week"
            onClicked: Plasmoid.configuration.view = root.weekView ? "list" : "week"
            display: QQC2.AbstractButton.IconOnly
            text: root.weekView ? i18n("Show the list") : i18n("Show the week")
            PlasmaComponents3.ToolTip.text: text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        PlasmaComponents3.ToolButton {
            Layout.alignment: Qt.AlignTop
            icon.name: "view-refresh"
            enabled: !root.busy && !root.needsSetup
            onClicked: root.refreshNow()
            display: QQC2.AbstractButton.IconOnly
            text: i18n("Refresh timetable")
            PlasmaComponents3.ToolTip.text: text
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }

    Kirigami.Separator {
        Layout.fillWidth: true
        visible: full.showList || full.showWeek || full.openItem !== null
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
            visible: root.errorText !== ""
            iconName: "dialog-warning"
            text: i18n("Turku Classes cannot run")
            explanation: Tools.plain(root.errorText)
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 2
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
            visible: full.ready && !root.weekView && !full.openItem && root.shownDays.length === 0
            iconName: "checkmark"
            text: i18n("No upcoming classes")
            explanation: root.refreshError ? "" : i18n("Enjoy the free time.")
        }

        WeekView {
            id: weekView
            anchors.fill: parent
            visible: full.showWeek
            zoom: full.zoom
            onOpened: (item, day) => full.open(item, day)
        }

        ClassDetails {
            anchors.fill: parent
            visible: full.ready && full.openItem !== null
            item: full.openItem
            day: full.openDay
            zoom: full.zoom
            onClosed: full.openItem = null
            onMarkAsked: on => full.mark(item, on)
            onHideAsked: on => full.setHidden({ title: item.title, ids: item.calendar_ids }, on)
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
                        spacing: Math.round(root.cfg.classSpacing * full.zoom)

                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            Layout.bottomMargin: Kirigami.Units.smallSpacing / 2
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
                                item: modelData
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
            visible: full.hiddenCourse !== null
            icon.name: "edit-undo-symbolic"
            text: i18n("Undo")
            onClicked: full.setHidden(full.hiddenCourse, false)
        }
    }
}
