import QtQuick
import org.kde.kirigami as Kirigami

// In the corner of a class that was changed in the last week.
Rectangle {
    anchors.top: parent.top
    anchors.right: parent.right
    anchors.margins: 3
    width: 7
    height: width
    radius: width / 2
    color: Kirigami.Theme.neutralTextColor
}
