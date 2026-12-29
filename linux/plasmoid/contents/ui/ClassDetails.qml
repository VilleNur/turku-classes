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

    readonly property var facts: {
        if (!item)
            return [];
        const list = [
            [i18n("Day"), day.label + " · " + Tools.longDate(day.date)],
            [i18n("Time"), item.all_day ? i18n("All day") : item.start + "–" + item.end],
            [i18n("Room"), item.room],
            [i18n("Place"), item.location !== item.room ? item.location : ""],
            [i18n("Calendar"), root.severalCalendars ? item.calendars.join(" + ") : ""],
            [i18n("Description"), item.description]
        ];
        return list.filter(f => f[1] !== "");
    }

    spacing: Kirigami.Units.smallSpacing
    Keys.onEscapePressed: closed()
    onVisibleChanged: if (visible) back.forceActiveFocus()

    PlasmaComponents3.ToolButton {
        id: back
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
            width: scroll.availableWidth
            spacing: Kirigami.Units.largeSpacing

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: details.item ? details.item.title + (details.item.cancelled ? "  " + i18n("(cancelled)") : "") : ""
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
}
