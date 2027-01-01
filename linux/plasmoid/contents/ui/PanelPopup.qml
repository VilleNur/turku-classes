import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami

// The pop-up of a widget on a panel: the timetable below a bar like Plasma's in the tray.
PlasmaExtras.Representation {
    id: popup

    readonly property alias page: timetable
    readonly property real margin: Kirigami.Units.largeSpacing
    readonly property real wantedWidth: timetable.Layout.preferredWidth + margin * 2
    readonly property real fittingHeight: timetable.Layout.preferredHeight + bar.implicitHeight + margin * 2
    // A moment later: the height depends on the width, and Plasma resizes the window at once,
    // in the middle of working out the height.
    property real wantedHeight: Kirigami.Units.gridUnit * 12
    function fit() { wantedHeight = fittingHeight; }
    onFittingHeightChanged: Qt.callLater(fit)
    Component.onCompleted: fit()

    // What changed while it was closed is laid out only when it opens. Plasma then gives the window
    // new limits, but in the middle of opening the window keeps its old size.
    Timer {
        id: settle
        property int tries: 0
        interval: 50
        onTriggered: {
            const w = popup.Window.window;
            if (!w || !root.expanded || (w.width === w.maximumWidth && w.height === w.maximumHeight))
                return;
            if (w.minimumWidth === w.maximumWidth && w.minimumHeight === w.maximumHeight) {
                w.width = w.maximumWidth;
                w.height = w.maximumHeight;
            }
            tries += 1;
            if (tries < 10)
                restart();
        }
    }
    function check() {
        settle.tries = 0;
        settle.restart();
    }
    onWantedHeightChanged: check()
    onWantedWidthChanged: check()
    Connections {
        target: root
        function onExpandedChanged() { popup.check(); }
    }

    component BarButton: PlasmaComponents3.ToolButton {
        display: QQC2.AbstractButton.IconOnly
        PlasmaComponents3.ToolTip.text: text
        PlasmaComponents3.ToolTip.visible: hovered
        PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
    }

    collapseMarginsHint: true
    // Plasma keeps the last size, also over a restart, but the list and the week need different ones.
    // So it can only have the size that fits.
    Layout.minimumWidth: wantedWidth
    Layout.preferredWidth: wantedWidth
    Layout.maximumWidth: wantedWidth
    Layout.minimumHeight: wantedHeight
    Layout.preferredHeight: wantedHeight
    Layout.maximumHeight: wantedHeight

    header: PlasmaExtras.PlasmoidHeading {
        id: bar

        RowLayout {
            id: row
            anchors.fill: parent
            spacing: Kirigami.Units.smallSpacing

            // The week's own row: first, so that the arrows stay in place.
            RowLayout {
                id: nav
                visible: timetable.showWeek
                spacing: 0
                WeekArrows { week: timetable.week }
                PlasmaComponents3.Label {
                    Layout.leftMargin: Kirigami.Units.smallSpacing
                    Layout.rightMargin: Kirigami.Units.smallSpacing
                    text: timetable.week.dates
                    color: root.weekOffset > 0 ? root.farColor : Kirigami.Theme.textColor
                }
                BarButton {
                    visible: timetable.week.canJumpBack
                    icon.name: "go-jump-today"
                    text: timetable.week.jumpText
                    onClicked: root.showWeekStart()
                }
            }
            Kirigami.Heading {
                id: title
                // How far the first class is says more than its name, which is right below.
                readonly property string notice: timetable.showWeek ? timetable.week.notice : ""
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.smallSpacing
                level: 5
                // Smaller still when the buttons need the room, and only then cut.
                fontSizeMode: Text.HorizontalFit
                minimumPointSize: Kirigami.Theme.smallFont.pointSize
                verticalAlignment: Text.AlignVCenter
                text: notice || root.barTitle
                color: notice ? root.farColor : Kirigami.Theme.textColor
                font.bold: notice !== ""
                textFormat: Text.PlainText
                maximumLineCount: 1
                elide: Text.ElideRight
            }
            PlasmaComponents3.Label {
                // Never at the cost of the title.
                visible: text !== "" && title.implicitWidth + implicitWidth + (nav.visible ? nav.implicitWidth : 0) + buttons.implicitWidth + row.spacing * 5 <= row.width
                text: root.updatedAt ? i18n("Updated %1", root.updatedAt) : ""
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
            }
            RowLayout {
                id: buttons
                spacing: 0

                BarButton {
                    visible: root.agenda !== null && (root.hasHidden || root.showHidden)
                    icon.name: root.showHidden ? "view-visible-symbolic" : "view-hidden-symbolic"
                    text: root.showHidden ? i18n("Hidden shown (click to hide)") : i18n("Show hidden")
                    onClicked: root.showHidden = !root.showHidden
                }
                BarButton {
                    visible: root.agenda !== null && root.hasHidden
                    icon.name: "view-list-details-symbolic"
                    text: i18n("List everything hidden")
                    onClicked: timetable.toggleHiddenList()
                }
                BarButton {
                    visible: root.agenda !== null
                    icon.name: root.weekView ? "view-calendar-list" : "view-calendar-week"
                    text: root.weekView ? i18n("Show the list") : i18n("Show the week")
                    onClicked: root.switchView()
                }
                BarButton {
                    icon.name: "configure"
                    text: i18n("Settings")
                    onClicked: Plasmoid.internalAction("configure").trigger()
                }
                BarButton {
                    icon.name: "window-pin"
                    checkable: true
                    checked: root.cfg.pin
                    text: i18n("Keep open")
                    onToggled: Plasmoid.configuration.pin = checked
                }
            }
        }
    }

    FullRepresentation {
        id: timetable
        anchors.fill: parent
        anchors.margins: popup.margin
    }
}
