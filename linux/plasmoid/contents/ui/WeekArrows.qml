import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

// To earlier and later days of a week view.
RowLayout {
    id: arrows
    required property var week
    spacing: 0

    component Arrow: PlasmaComponents3.ToolButton {
        display: QQC2.AbstractButton.IconOnly
        PlasmaComponents3.ToolTip.text: text
        PlasmaComponents3.ToolTip.visible: hovered
        PlasmaComponents3.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
    Arrow {
        icon.name: "go-previous-symbolic"
        text: i18n("Earlier days")
        enabled: root.weekOffset > root.weekStart
        onClicked: root.showWeek(arrows.week.earlier)
    }
    Arrow {
        icon.name: "go-next-symbolic"
        text: i18n("Later days")
        // Nothing to see after the last class.
        enabled: root.schedule !== null && root.schedule.later !== null
        onClicked: root.showWeek(arrows.week.empty ? root.schedule.later.days_away : root.weekOffset + root.cfg.weekDays)
    }
}
