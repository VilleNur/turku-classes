import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// The coming days as columns with hours, or below each other when there is no room for columns.
ColumnLayout {
    id: week

    property real zoom: 1
    // On a panel and on a wide desktop widget, the dates and the arrows are in the bar above.
    property bool navInBar: false
    readonly property var self: week
    signal opened(var item, var day)
    signal markAsked(var item)

    readonly property var schedule: root.schedule
    readonly property var days: Tools.weekDays(schedule ? schedule.days : [], root.cfg.weekend)
    readonly property int wholeDays: days.filter(d => !d.line).length
    readonly property bool empty: !days.some(d => d.items.length > 0)
    readonly property var hours: Tools.hours(days)
    // Hours that are free on all days are only a band, until it is clicked.
    readonly property var freeHours: root.cfg.freeHours === "show" ? [] : Tools.freeHours(days)
    readonly property int freeCount: freeHours.reduce((n, f) => n + f.to - f.from, 0)
    property bool freeOpen: false
    // These days are later than today, and there are no classes before them.
    readonly property var first: Tools.firstClasses(schedule)
    // Where the arrow back goes. The days before the first classes are known to be empty.
    readonly property int earlier: Math.max(root.weekStart, first ? 0 : root.weekOffset - root.cfg.weekDays)
    readonly property string dates: {
        const all = schedule ? schedule.days : [];
        if (all.length === 0)
            return "";
        const from = Tools.shortDate(all[0].date), to = Tools.shortDate(all[all.length - 1].date);
        return from === to ? from : from + "–" + to;
    }
    // Later days must not look like this week. Their dates are shown, so not here.
    readonly property string notice: !first ? "" : first.days_away === 1 ? i18n("Next class tomorrow") : i18n("Next class in %1 days", first.days_away)
    // One step back is what the arrow does.
    readonly property bool canJumpBack: earlier > root.weekStart
    readonly property string jumpText: root.weekStart > 0 && schedule ? i18n("Back to %1", Tools.shortDate(Tools.dayAfter(schedule.today, root.weekStart))) : i18n("Today")
    readonly property bool hasAllDay: days.some(d => d.items.some(i => i.all_day))

    readonly property real lineSize: Kirigami.Units.smallSpacing + 1   // a weekend day without classes
    readonly property string weekText: days.length > 0 ? i18nc("The number of a week, in short", "W%1", Tools.weekNumber(days[0].date)) : ""
    readonly property real hourWidth: Math.max(hourMetrics.advanceWidth, dateMetrics.advanceWidth(weekText)) + Kirigami.Units.smallSpacing
    readonly property bool columns: width - hourWidth - (days.length - wholeDays) * (lineSize + 2) >= wholeDays * Kirigami.Units.gridUnit * 3.9 * zoom

    // The date beside the name of the day, when all the days have room for it.
    readonly property var weights: Tools.columnWidths(days)
    // A scroll bar takes some of the width, also from the names of the days, so that they stay above their columns.
    readonly property real unitWidth: ((scroll.availableWidth || width) - hourWidth - (days.length - wholeDays) * lineSize - days.length * 2) / Math.max(1, weights.reduce((a, b) => a + b, 0))
    readonly property bool oneLine: days.every((d, i) => d.line || besideDate(d) + dateMetrics.advanceWidth(Tools.shortDate(d.date)) <= unitWidth * weights[i])
    function besideDate(d) {
        return dayMetrics.advanceWidth(dayName(d)) + Kirigami.Units.smallSpacing + 2;
    }
    // A new week in the middle has its number too, if it fits.
    function dateText(d, index) {
        const date = Tools.shortDate(d.date);
        if (index === 0 || !Tools.isMonday(d.date))
            return date;
        const both = date + "  " + i18nc("The number of a week, in short", "W%1", Tools.weekNumber(d.date));
        return (oneLine ? besideDate(d) : 0) + dateMetrics.advanceWidth(both) <= unitWidth * weights[index] ? both : date;
    }

    // Below each other, the first day and each Monday have the number of their week.
    function rowDate(d, index) {
        return Tools.shortDate(d.date) + (index === 0 || Tools.isMonday(d.date) ? "  " + i18nc("The number of a week, in short", "W%1", Tools.weekNumber(d.date)) : "");
    }

    // How high it would like to be, for the pop-up.
    readonly property real wantedHeight: (navInBar ? 0 : nav.implicitHeight + spacing)
        + (empty ? Kirigami.Units.gridUnit * 9
                 : columns ? Kirigami.Units.gridUnit * (3 + (hours.to - hours.from - freeCount) * 2.8 + freeHours.length) : rows.implicitHeight)

    function dayName(d) {
        return d.days_away === 0 ? i18n("Today") : d.weekday.slice(0, 3);
    }

    function dayColor(d) {
        return d.days_away === 0 ? root.accentColor : root.weekOffset > 0 ? root.farColor : Kirigami.Theme.textColor;
    }

    spacing: Kirigami.Units.smallSpacing

    Connections {
        target: root
        function onExpandedChanged() { week.freeOpen = false; }
        function onWeekOffsetChanged() { week.freeOpen = false; }
    }

    TextMetrics {
        id: hourMetrics
        font.pointSize: Kirigami.Theme.smallFont.pointSize * week.zoom
        text: "00"
    }

    FontMetrics {
        id: dayMetrics
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: Kirigami.Theme.defaultFont.pointSize * week.zoom
        font.bold: true
    }
    FontMetrics {
        id: dateMetrics
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: hourMetrics.font.pointSize
    }

    RowLayout {
        id: nav
        visible: !week.navInBar
        Layout.fillWidth: true
        spacing: 0

        PlasmaComponents3.Label {
            Layout.leftMargin: Kirigami.Units.smallSpacing
            text: week.dates
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * week.zoom
            color: root.weekOffset > 0 ? root.farColor : Kirigami.Theme.textColor
        }
        PlasmaComponents3.Label {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            text: week.notice
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * week.zoom
            font.bold: true
            color: root.farColor
            elide: Text.ElideRight
        }
        PlasmaComponents3.ToolButton {
            visible: week.canJumpBack
            icon.name: "go-jump-today"
            text: week.jumpText
            onClicked: root.showWeekStart()
        }
        // On the right: Plasma's own arrow is above the left side. Last, so that they stay in place.
        WeekArrows { week: week.self }
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 2
            visible: week.empty && week.schedule !== null
            iconName: "checkmark"
            text: {
                const n = week.schedule ? week.schedule.days.length : 0;
                if (root.weekOffset > 0)
                    return i18n("No classes on these days");
                return n === 1 ? i18n("No classes today") : i18n("No classes in the next %1 days", n);
            }
            explanation: {
                const l = week.schedule ? week.schedule.later : null;
                if (!l)
                    return i18n("No later classes either.");
                const day = l.weekday + " " + Tools.shortDate(l.date);
                return l.days_away === 1 ? i18n("Next class: %1 (tomorrow)", day) : i18n("Next class: %1 (in %2 days)", day, l.days_away);
            }
            helpfulAction: week.schedule && week.schedule.later ? showLater : null
        }
        QQC2.Action {
            id: showLater
            icon.name: "go-next-symbolic"
            text: i18n("Show those days")
            onTriggered: root.showWeek(week.schedule.later.days_away)
        }

        // Columns: the names of the days, all-day classes, and the hours below them.
        ColumnLayout {
            anchors.fill: parent
            visible: !week.empty && week.columns
            spacing: 2

            RowLayout {
                Layout.fillWidth: true
                spacing: 2
                PlasmaComponents3.Label {
                    Layout.preferredWidth: week.hourWidth - parent.spacing
                    Layout.alignment: Qt.AlignTop
                    topPadding: dayMetrics.ascent - dateMetrics.ascent   // on the line of the days
                    rightPadding: Kirigami.Units.smallSpacing - parent.spacing
                    horizontalAlignment: Text.AlignRight
                    text: week.weekText
                    font.pointSize: hourMetrics.font.pointSize
                    color: Kirigami.Theme.disabledTextColor
                }
                Repeater {
                    model: week.columns ? week.days : []
                    delegate: ColumnLayout {
                        id: head
                        required property var modelData
                        required property int index
                        readonly property real exactWidth: modelData.line ? week.lineSize : week.unitWidth * week.weights[index]
                        Layout.minimumWidth: exactWidth
                        Layout.preferredWidth: exactWidth
                        Layout.maximumWidth: exactWidth
                        Layout.alignment: Qt.AlignTop
                        spacing: 0
                        GridLayout {
                            visible: !head.modelData.line
                            Layout.fillWidth: true
                            columns: week.oneLine ? 2 : 1
                            rowSpacing: 0
                            columnSpacing: Kirigami.Units.smallSpacing
                            PlasmaComponents3.Label {
                                Layout.fillWidth: !week.oneLine
                                Layout.alignment: Qt.AlignBaseline
                                text: week.dayName(head.modelData)
                                font.bold: true
                                font.pointSize: Kirigami.Theme.defaultFont.pointSize * week.zoom
                                color: week.dayColor(head.modelData)
                                elide: Text.ElideRight
                            }
                            PlasmaComponents3.Label {
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignBaseline
                                text: week.dateText(head.modelData, head.index)
                                font.pointSize: Kirigami.Theme.smallFont.pointSize * week.zoom
                                color: Kirigami.Theme.disabledTextColor
                                elide: Text.ElideRight
                            }
                        }
                        Repeater {
                            model: head.modelData.items.filter(i => i.all_day)
                            delegate: ClassBlock {
                                required property var modelData
                                item: modelData
                                zoom: week.zoom
                                Layout.fillWidth: true
                                Layout.preferredHeight: lineHeight + Kirigami.Units.smallSpacing
                                onOpened: week.opened(item, head.modelData)
                                onMarkAsked: week.markAsked(item)
                            }
                        }
                    }
                }
            }

            PlasmaComponents3.ScrollView {
                id: scroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth
                QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

                Item {
                    id: grid
                    readonly property int count: week.hours.to - week.hours.from
                    readonly property var bands: week.freeOpen ? [] : week.freeHours
                    readonly property real bandHeight: hourMetrics.height + Kirigami.Units.smallSpacing
                    readonly property real hourHeight: Math.max(Kirigami.Units.gridUnit * 1.5 * week.zoom,
                        (scroll.availableHeight - 1 - bands.length * bandHeight) / (count - (week.freeOpen ? 0 : week.freeCount)))
                    function place(minute) {
                        return Tools.place(minute, week.hours.from, bands, hourHeight, bandHeight);
                    }
                    width: scroll.availableWidth
                    implicitHeight: place(week.hours.to * 60) + 1

                    Repeater {
                        model: grid.count + 1
                        delegate: Item {
                            required property int index
                            readonly property int hour: week.hours.from + index
                            visible: !grid.bands.some(b => hour > b.from && hour < b.to)
                            y: Math.round(grid.place(hour * 60))
                            width: grid.width
                            PlasmaComponents3.Label {
                                // The band has its hours in it.
                                visible: parent.index < grid.count && !grid.bands.some(b => parent.hour === b.from)
                                text: parent.hour
                                width: week.hourWidth - Kirigami.Units.smallSpacing
                                horizontalAlignment: Text.AlignRight
                                font.pointSize: hourMetrics.font.pointSize
                                color: Kirigami.Theme.disabledTextColor
                            }
                            Rectangle {
                                x: week.hourWidth
                                width: parent.width - x
                                height: 1
                                color: root.tint(Kirigami.Theme.textColor, 0.12)
                            }
                        }
                    }

                    Repeater {
                        model: week.freeHours
                        delegate: Rectangle {
                            id: band
                            required property var modelData
                            readonly property string hoursText: i18n("%1–%2 · no classes", modelData.from, modelData.to)
                            // Beside the hours when they are open.
                            x: week.freeOpen ? week.hourWidth : 0
                            y: Math.round(grid.place(modelData.from * 60)) + 1
                            width: grid.width - x
                            height: Math.round(grid.place(modelData.to * 60)) - y
                            color: root.tint(Kirigami.Theme.textColor, bandHover.hovered || activeFocus ? 0.14 : week.freeOpen ? 0.04 : 0.08)

                            function toggle() {
                                week.freeOpen = !week.freeOpen;
                            }
                            activeFocusOnTab: true
                            Accessible.role: Accessible.Button
                            Accessible.name: hoursText
                            Accessible.onPressAction: toggle()
                            Keys.onReturnPressed: toggle()
                            Keys.onEnterPressed: toggle()
                            Keys.onSpacePressed: toggle()

                            PlasmaComponents3.Label {
                                anchors.centerIn: parent
                                text: band.hoursText
                                font.pointSize: hourMetrics.font.pointSize
                                opacity: 0.85
                            }
                            HoverHandler {
                                id: bandHover
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: band.toggle()
                            }
                            PlasmaComponents3.ToolTip {
                                visible: bandHover.hovered
                                text: week.freeOpen ? i18n("Click to condense these hours") : i18n("Click to open these hours")
                                delay: Kirigami.Units.toolTipDelay
                            }
                        }
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: week.hourWidth
                        spacing: 2
                        Repeater {
                            model: week.columns ? week.days : []
                            delegate: Item {
                                id: column
                                required property var modelData
                                required property int index
                                readonly property real exactWidth: modelData.line ? week.lineSize : week.unitWidth * week.weights[index]
                                Layout.fillHeight: true
                                Layout.minimumWidth: exactWidth
                                Layout.preferredWidth: exactWidth
                                Layout.maximumWidth: exactWidth

                                WeekendLine {
                                    visible: column.modelData.line
                                    anchors.fill: parent
                                    day: column.modelData
                                }
                                Repeater {
                                    model: Tools.lanes(column.modelData.items)
                                    delegate: ClassBlock {
                                        required property var modelData
                                        item: modelData.item
                                        narrow: modelData.lanes > 1
                                        zoom: week.zoom
                                        x: column.width / modelData.lanes * modelData.lane
                                        width: column.width / modelData.lanes - (modelData.lane < modelData.lanes - 1 ? 1 : 0)
                                        y: grid.place(item.from_min) + 1
                                        height: Math.max(lineHeight + 2, grid.place(item.to_min) - grid.place(item.from_min) - 1)
                                        onOpened: week.opened(item, column.modelData)
                                        onMarkAsked: week.markAsked(item)
                                    }
                                }
                                // The time now.
                                Rectangle {
                                    visible: column.modelData.days_away === 0 && root.nowMinute >= week.hours.from * 60 && root.nowMinute <= week.hours.to * 60
                                    y: Math.round(grid.place(root.nowMinute)) - 1
                                    width: parent.width
                                    height: 2
                                    color: Kirigami.Theme.negativeTextColor
                                }
                            }
                        }
                    }
                }
            }
        }

        // Rows: a day on each, its classes below each other.
        PlasmaComponents3.ScrollView {
            id: rowScroll
            anchors.fill: parent
            visible: !week.empty && !week.columns
            contentWidth: availableWidth
            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

            ColumnLayout {
                id: rows
                width: rowScroll.availableWidth
                spacing: Kirigami.Units.smallSpacing
                Repeater {
                    model: week.columns ? [] : week.days
                    delegate: RowLayout {
                        id: dayRow
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        WeekendLine {
                            visible: dayRow.modelData.line
                            Layout.fillWidth: true
                            implicitHeight: week.lineSize
                            day: dayRow.modelData
                        }
                        ColumnLayout {
                            visible: !dayRow.modelData.line
                            Layout.preferredWidth: Math.max(Kirigami.Units.gridUnit * 3 * week.zoom, ...week.days.map((d, i) => dateMetrics.advanceWidth(week.rowDate(d, i)) + Kirigami.Units.smallSpacing))
                            Layout.alignment: Qt.AlignTop
                            spacing: 0
                            PlasmaComponents3.Label {
                                text: week.dayName(dayRow.modelData)
                                font.bold: true
                                font.pointSize: Kirigami.Theme.defaultFont.pointSize * week.zoom
                                color: week.dayColor(dayRow.modelData)
                            }
                            PlasmaComponents3.Label {
                                text: week.rowDate(dayRow.modelData, dayRow.index)
                                font.pointSize: Kirigami.Theme.smallFont.pointSize * week.zoom
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }
                        ColumnLayout {
                            visible: !dayRow.modelData.line
                            Layout.fillWidth: true
                            Layout.alignment: dayRow.modelData.items.length > 0 ? Qt.AlignTop : Qt.AlignVCenter
                            spacing: 2
                            PlasmaComponents3.Label {
                                visible: dayRow.modelData.items.length === 0
                                text: i18n("No classes")
                                font.pointSize: Kirigami.Theme.smallFont.pointSize * week.zoom
                                color: Kirigami.Theme.disabledTextColor
                            }
                            Repeater {
                                model: dayRow.modelData.items
                                delegate: ClassBlock {
                                    required property var modelData
                                    item: modelData
                                    zoom: week.zoom
                                    showTime: true
                                    Layout.fillWidth: true
                                    onOpened: week.opened(item, dayRow.modelData)
                                    onMarkAsked: week.markAsked(item)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
