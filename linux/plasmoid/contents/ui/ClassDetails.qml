import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// Everything that is known about one class, in place of the timetable.
ColumnLayout {
    id: details

    property var item: null
    property var day: null
    property real zoom: 1
    signal closed()
    signal markAsked(bool on)
    signal hideAsked(bool wholeCourse, bool on)

    readonly property var facts: {
        if (!item)
            return [];
        const list = [
            [i18n("Changed in the last week"), item.change || ""],
            [i18n("Day"), day.label + " · " + Tools.longDate(day.date)],
            [i18n("Time"), item.all_day ? i18n("All day") : item.start + "–" + item.end],
            [i18n("Room"), item.location],
            [i18n("Calendar"), root.severalCalendars ? item.calendars.join(" + ") : ""],
            [i18n("Description"), item.description]
        ];
        return list.filter(f => f[1] !== "");
    }

    // How high it would like to be, for the pop-up.
    readonly property real wantedHeight: (back.visible ? back.implicitHeight + spacing : 0) + content.implicitHeight + spacing + buttons.implicitHeight

    spacing: Kirigami.Units.smallSpacing
    Keys.onEscapePressed: closed()
    onVisibleChanged: if (visible) (back.visible ? back : details).forceActiveFocus()

    PlasmaComponents3.ToolButton {
        id: back
        visible: !root.arrowThere   // the arrow above does this
        icon.name: "go-previous-symbolic"
        text: i18n("Back")
        onClicked: details.closed()
        Keys.onEscapePressed: details.closed()
    }

    PlasmaComponents3.ScrollView {
        id: scroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

        ColumnLayout {
            id: content
            width: scroll.availableWidth
            spacing: Kirigami.Units.largeSpacing

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: details.item ? (details.item.important ? "★ " : "") + details.item.title + (details.item.cancelled ? "  " + i18n("(cancelled)") : "") : ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.bold: true
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * details.zoom * 1.2
            }
            Repeater {
                model: details.facts
                delegate: ColumnLayout {
                    id: fact
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 0
                    PlasmaComponents3.Label {
                        text: fact.modelData[0]
                        font.pointSize: Kirigami.Theme.smallFont.pointSize * details.zoom
                        color: Kirigami.Theme.disabledTextColor
                    }
                    // Can be selected and copied.
                    Kirigami.SelectableLabel {
                        Layout.fillWidth: true
                        text: fact.modelData[1]
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        font.pointSize: Kirigami.Theme.defaultFont.pointSize * details.zoom
                    }
                }
            }
        }
    }

    // Below each other when there is no room side by side.
    Flow {
        id: buttons
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing
        PlasmaComponents3.Button {
            icon.name: details.item && details.item.important ? "starred-symbolic" : "non-starred-symbolic"
            text: details.item && details.item.important ? i18n("Remove the important mark") : i18n("Mark as important")
            onClicked: details.markAsked(!details.item.important)
            PlasmaComponents3.ToolTip.visible: hovered
            PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
            PlasmaComponents3.ToolTip.text: i18n("Alt+click on a class in the timetable does the same")
        }
        PlasmaComponents3.Button {
            readonly property bool off: details.item !== null && details.item.class_hidden
            // No use while the whole course is hidden.
            visible: off || (details.item !== null && !details.item.course_hidden)
            icon.name: off ? "view-visible-symbolic" : "view-hidden-symbolic"
            text: off ? i18n("Show this class again") : i18n("Hide this class")
            onClicked: details.hideAsked(false, !off)
        }
        PlasmaComponents3.Button {
            readonly property bool off: details.item !== null && details.item.course_hidden
            icon.name: off ? "view-visible-symbolic" : "view-hidden-symbolic"
            text: off ? i18n("Show the whole course again") : i18n("Hide the whole course")
            onClicked: details.hideAsked(true, !off)
        }
    }
}
