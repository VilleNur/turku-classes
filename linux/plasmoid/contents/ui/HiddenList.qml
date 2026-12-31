import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// Every hidden course and class, in place of the timetable.
ColumnLayout {
    id: hiddenList

    property var entries: []
    property real zoom: 1
    signal closed()
    signal showAsked(var entry)

    // How high it would like to be, for the pop-up.
    readonly property real wantedHeight: (back.visible ? back.implicitHeight + spacing : 0) + content.implicitHeight

    spacing: Kirigami.Units.smallSpacing
    Keys.onEscapePressed: closed()
    onVisibleChanged: if (visible) (back.visible ? back : hiddenList).forceActiveFocus()

    PlasmaComponents3.ToolButton {
        id: back
        visible: !root.arrowThere   // the arrow above does this
        icon.name: "go-previous-symbolic"
        text: i18n("Back")
        onClicked: hiddenList.closed()
        Keys.onEscapePressed: hiddenList.closed()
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
                text: i18n("Hidden")
                font.bold: true
                font.pointSize: Kirigami.Theme.defaultFont.pointSize * hiddenList.zoom * 1.2
            }
            Repeater {
                model: hiddenList.entries
                delegate: RowLayout {
                    id: entry
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: entry.modelData.title
                            textFormat: Text.PlainText   // names come from outside
                            wrapMode: Text.Wrap
                            font.pointSize: Kirigami.Theme.defaultFont.pointSize * hiddenList.zoom
                        }
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: {
                                const h = entry.modelData;
                                return h.course
                                    ? i18np("Whole course · %1 class to come, on %2", "Whole course · %1 classes to come, next on %2", h.sessions, h.weekday + " " + Tools.longDate(h.date))
                                    : Tools.hiddenWhen(h, i18n("All day"));
                            }
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            color: Kirigami.Theme.disabledTextColor
                            font.pointSize: Kirigami.Theme.smallFont.pointSize * hiddenList.zoom
                        }
                    }
                    PlasmaComponents3.Button {
                        icon.name: "view-visible-symbolic"
                        text: i18n("Show again")
                        Accessible.name: text + ": " + entry.modelData.title
                        onClicked: hiddenList.showAsked(entry.modelData)
                    }
                }
            }
        }
    }
}
