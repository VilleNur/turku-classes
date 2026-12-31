import QtQuick
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

MouseArea {
    id: compact

    property bool wasExpanded: false

    acceptedButtons: Qt.LeftButton | Qt.MiddleButton
    hoverEnabled: true
    onPressed: mouse => {
        wasExpanded = root.expanded;
        if (mouse.button === Qt.LeftButton)
            Tools.hideHoverBox(compact);
    }
    onClicked: mouse => {
        if (mouse.button === Qt.MiddleButton)
            root.refreshNow();
        else
            root.expanded = !wasExpanded;
    }

    Kirigami.Icon {
        id: icon
        anchors.fill: parent
        source: Plasmoid.icon
        active: compact.containsMouse
        opacity: root.checking ? 0.35 : root.errorText || root.needsSetup ? 0.6 : 1
        Behavior on opacity {
            NumberAnimation { duration: Kirigami.Units.shortDuration }
        }
    }

    // Countdown to the next class, or NOW during one.
    Rectangle {
        id: badge
        visible: root.countdownText !== ""
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.rightMargin: -Math.round(height * 0.15)
        anchors.bottomMargin: -Math.round(height * 0.1)
        height: Math.max(9, Math.round(Math.min(compact.width, compact.height) * 0.5))
        width: Math.max(height, badgeLabel.implicitWidth + Math.round(height * 0.5))
        radius: height / 2
        color: root.nextItem && root.nextItem.ongoing ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.highlightColor
        border.width: 1
        border.color: Qt.rgba(0, 0, 0, 0.25)

        PlasmaComponents3.Label {
            id: badgeLabel
            anchors.centerIn: parent
            text: root.countdownText
            font.pixelSize: Math.round(badge.height * 0.78)
            font.bold: true
            color: "white"
        }
    }

    // Small warning dot when the last download failed.
    Rectangle {
        visible: !badge.visible && (root.errorText !== "" || root.refreshError !== "")
        anchors.right: parent.right
        anchors.top: parent.top
        width: Math.max(6, Math.round(compact.width * 0.28))
        height: width
        radius: width / 2
        color: Kirigami.Theme.neutralTextColor
    }
}
