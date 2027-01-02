import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// One class: time on the left, title and room on the right. Others' classes are lighter.
Item {
    id: row

    required property var item
    property bool far: false   // a week or more ahead
    property bool first: false // right under the heading of its day, so without space above
    property real zoom: 1
    property real timeWidth: 0
    signal opened()
    signal markAsked()          // Alt+click

    readonly property real spaceAbove: first ? 0 : Kirigami.Units.smallSpacing
    implicitHeight: spaceAbove + content.implicitHeight + Kirigami.Units.smallSpacing
    Layout.fillWidth: true

    readonly property real progress: item.ongoing ? Math.min(1, Math.max(0, (root.nowTs - item.start_ts) / Math.max(1, item.end_ts - item.start_ts))) : 0

    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: [item.hidden ? i18n("Hidden") : "", item.important ? i18n("Important") : "", item.title, item.start, item.room, item.change || ""].filter(s => s !== "").join(", ")
    Accessible.onPressAction: opened()
    Keys.onReturnPressed: opened()
    Keys.onEnterPressed: opened()
    Keys.onSpacePressed: opened()

    Rectangle {
        anchors.fill: parent
        anchors.leftMargin: -Kirigami.Units.smallSpacing
        anchors.rightMargin: -Kirigami.Units.smallSpacing
        radius: Kirigami.Units.cornerRadius
        visible: hover.hovered || row.activeFocus
        color: root.tint(Kirigami.Theme.textColor, 0.07)
    }

    // Gentle highlight behind the class that is on now.
    Rectangle {
        anchors.fill: parent
        anchors.leftMargin: -Kirigami.Units.smallSpacing
        anchors.rightMargin: -Kirigami.Units.smallSpacing
        radius: Kirigami.Units.cornerRadius
        visible: row.item.ongoing && row.item.mine
        color: root.tint(root.accentColor, 0.12)
    }

    // The colours of the calendars it is in, one above the other.
    Column {
        id: bar
        visible: root.showBars
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.topMargin: row.spaceAbove
        anchors.bottomMargin: Kirigami.Units.smallSpacing
        width: 4
        Repeater {
            model: row.item.colours
            Rectangle {
                required property string modelData
                width: bar.width
                height: bar.height / row.item.colours.length
                radius: row.item.colours.length > 1 ? 0 : 2
                color: Tools.calendarColour(modelData, root.darkTheme)
            }
        }
    }

    RowLayout {
        id: content
        opacity: row.item.hidden ? 0.4 : row.item.mine ? 1 : 0.65
        anchors.left: parent.left
        anchors.leftMargin: root.showBars ? bar.width + Kirigami.Units.largeSpacing : 0
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.topMargin: row.spaceAbove
        spacing: Kirigami.Units.largeSpacing

        PlasmaComponents3.Label {
            Layout.preferredWidth: row.timeWidth
            Layout.alignment: Qt.AlignTop
            text: row.item.all_day ? i18n("ALL DAY")
                : row.item.ongoing ? i18n("NOW") + "–" + row.item.end
                : row.item.start + "–" + row.item.end
            color: row.item.cancelled ? Kirigami.Theme.disabledTextColor : row.far ? root.farColor : root.accentColor
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * row.zoom
            font.features: { "tnum": 1 }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: (row.item.important ? "★ " : "") + root.nameOf(row.item)
                    + (row.item.cancelled ? "  " + i18n("(cancelled)") : "")
                    + (root.cfg.showRooms && !root.cfg.roomOwnLine && row.item.room ? "  ·  " + row.item.room : "")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * row.zoom
                font.strikeout: row.item.cancelled
                font.bold: row.item.important
                color: row.item.cancelled ? Kirigami.Theme.disabledTextColor : Kirigami.Theme.textColor
            }
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                visible: root.cfg.showRooms && root.cfg.roomOwnLine && row.item.room !== ""
                text: row.item.room
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * row.zoom * 0.9
                color: Kirigami.Theme.disabledTextColor
            }
            // How far the current class has got.
            Rectangle {
                visible: row.item.ongoing
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.smallSpacing
                implicitHeight: 3
                radius: 1.5
                color: root.tint(root.accentColor, 0.25)
                Rectangle {
                    width: parent.width * row.progress
                    height: parent.height
                    radius: parent.radius
                    color: root.accentColor
                }
            }
        }
    }

    HiddenIcon {
        visible: row.item.hidden
        opacity: 0.6
    }
    ChangeDot {
        visible: (row.item.change || "") !== ""
    }

    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        id: tap
        onTapped: tap.point.modifiers & Qt.AltModifier ? row.markAsked() : row.opened()
    }
    PlasmaComponents3.ToolTip {
        visible: hover.hovered && text !== ""
        text: [
            root.severalCalendars ? row.item.calendars.join(" + ") : "",
            row.item.location !== row.item.room ? row.item.location : "",
            row.item.description,
            row.item.change || ""
        ].filter(s => s !== "").join("\n")
        textFormat: Text.PlainText
        delay: Kirigami.Units.toolTipDelay
    }
}
