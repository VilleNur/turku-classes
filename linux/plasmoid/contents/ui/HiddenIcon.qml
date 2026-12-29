import QtQuick
import org.kde.kirigami as Kirigami

// In the corner of a hidden course's class, when hidden ones are shown.
Kirigami.Icon {
    anchors.bottom: parent.bottom
    anchors.right: parent.right
    anchors.margins: 2
    width: Kirigami.Units.iconSizes.small
    height: width
    source: "view-hidden-symbolic"
}
