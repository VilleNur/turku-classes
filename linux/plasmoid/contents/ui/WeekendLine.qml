import QtQuick
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// A weekend day without classes, as a thin line.
Rectangle {
    id: line
    required property var day
    color: root.tint(Kirigami.Theme.textColor, 0.35)

    HoverHandler {
        id: hover
        margin: Kirigami.Units.smallSpacing
    }
    PlasmaComponents3.ToolTip {
        visible: hover.hovered
        text: i18n("%1 %2: no classes", line.day.weekday, Tools.shortDate(line.day.date))
        textFormat: Text.PlainText
        delay: Kirigami.Units.toolTipDelay
    }
}
