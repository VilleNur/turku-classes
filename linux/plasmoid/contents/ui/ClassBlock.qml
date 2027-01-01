import QtQuick
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// One class in the week view. Finished and others' classes are lighter.
Item {
    id: block

    required property var item
    property real zoom: 1
    // Without the course code, where the program has left it out.
    readonly property string name: item.name || item.title
    property bool showTime: false   // the time first, where no hours are beside the class
    signal opened()

    readonly property bool finished: item.end_ts <= root.nowTs
    readonly property bool ongoing: !item.all_day && !item.cancelled && item.start_ts <= root.nowTs && !finished
    readonly property color colour: item.cancelled ? Kirigami.Theme.disabledTextColor
        : item.colours.length > 0 ? Tools.calendarColour(item.colours[0], root.darkTheme) : root.accentColor
    readonly property string time: item.all_day ? i18n("All day") : item.start + "–" + item.end
    readonly property real lineHeight: metrics.height
    readonly property int lines: Math.max(1, Math.floor((height - Kirigami.Units.smallSpacing) / lineHeight))
    readonly property bool roomShown: root.cfg.showRooms && item.room !== "" && (showTime || lines > 1)

    implicitHeight: texts.implicitHeight + Kirigami.Units.smallSpacing
    readonly property real strength: item.hidden ? 0.4 : finished ? 0.45 : item.mine ? 1 : 0.65
    clip: true

    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: [item.hidden ? i18n("Hidden") : "", item.important ? i18n("Important") : "", item.title, time, item.room, item.change || ""].filter(s => s !== "").join(", ")
    Accessible.onPressAction: opened()
    Keys.onReturnPressed: opened()
    Keys.onEnterPressed: opened()
    Keys.onSpacePressed: opened()

    FontMetrics {
        id: metrics
        font.pointSize: Kirigami.Theme.smallFont.pointSize * block.zoom
    }

    FontMetrics {
        id: nameMetrics
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: metrics.font.pointSize
        font.bold: true
    }
    readonly property var shownName: Tools.wholeWords((item.important ? "★ " : "") + name, (s, scale) => nameMetrics.advanceWidth(s) * scale <= texts.width)

    // Not see-through: a line of the hours behind the text would look like a cancelled class.
    Rectangle {
        visible: !block.showTime && !block.item.all_day
        anchors.fill: parent
        color: Kirigami.Theme.backgroundColor
    }
    Rectangle {
        anchors.fill: parent
        opacity: block.strength
        color: root.tint(block.colour, hover.hovered || block.activeFocus ? 0.32 : block.ongoing || block.item.important ? 0.28 : 0.15)
        border.width: block.item.important ? 2 : block.ongoing || block.activeFocus ? 1 : 0
        border.color: block.colour
    }
    Column {
        id: bar
        opacity: block.strength
        width: 3
        height: parent.height
        Repeater {
            model: block.item.colours.length > 0 && !block.item.cancelled ? block.item.colours : [""]
            Rectangle {
                required property string modelData
                width: bar.width
                height: bar.height / Math.max(1, block.item.cancelled ? 1 : block.item.colours.length)
                color: modelData === "" ? block.colour : Tools.calendarColour(modelData, root.darkTheme)
            }
        }
    }

    Column {
        id: texts
        opacity: block.strength
        anchors.left: bar.right
        anchors.leftMargin: Kirigami.Units.smallSpacing
        anchors.right: parent.right
        anchors.rightMargin: 2
        y: Kirigami.Units.smallSpacing / 2

        PlasmaComponents3.Label {
            width: parent.width
            text: block.shownName.text
            textFormat: Text.PlainText
            font.pointSize: metrics.font.pointSize * block.shownName.scale
            font.bold: true
            font.strikeout: block.item.cancelled
            wrapMode: Text.Wrap
            elide: Text.ElideRight
            maximumLineCount: block.showTime ? 2 : Math.max(1, block.lines - (block.roomShown ? 1 : 0) - (block.lines > 3 ? 1 : 0))
        }
        PlasmaComponents3.Label {
            width: parent.width
            visible: block.showTime || block.roomShown
            text: [block.showTime ? block.time : "", block.roomShown ? block.item.room : ""].filter(s => s !== "").join("  ·  ")
            textFormat: Text.PlainText
            font.pointSize: metrics.font.pointSize
            elide: Text.ElideRight
        }
        PlasmaComponents3.Label {
            width: parent.width
            visible: !block.showTime && block.lines > 3
            text: block.time
            textFormat: Text.PlainText
            font.pointSize: metrics.font.pointSize
            elide: Text.ElideRight
        }
    }

    HiddenIcon {
        opacity: block.strength
        visible: block.item.hidden
    }
    ChangeDot {
        opacity: block.strength
        visible: (block.item.change || "") !== ""
    }

    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        onTapped: block.opened()
    }
    PlasmaComponents3.ToolTip {
        visible: hover.hovered
        text: [block.item.title + (block.item.cancelled ? "  " + i18n("(cancelled)") : "") + (block.item.hidden ? "  " + i18n("(hidden)") : ""), block.time, block.item.room, block.item.change || ""].filter(s => s !== "").join("\n")
        textFormat: Text.PlainText   // names come from outside
        delay: Kirigami.Units.toolTipDelay
    }
}
