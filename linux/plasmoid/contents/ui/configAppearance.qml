import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid

KCM.SimpleKCM {
    id: page

    property string cfg_view
    property string cfg_arrow
    property alias cfg_weekDays: weekDaysSpin.value
    property alias cfg_weekNext: weekNextCheck.checked
    property string cfg_weekend
    property string cfg_freeHours
    property alias cfg_days: daysCombo.currentIndex
    property alias cfg_ctrlClick: ctrlClickCheck.checked
    property string cfg_accent
    property alias cfg_textScale: scaleSlider.value
    property alias cfg_classSpacing: classSpacingSlider.value
    property alias cfg_daySpacing: daySpacingSlider.value
    property alias cfg_popupHeight: heightSlider.value
    property alias cfg_fitAll: fitAllCheck.checked
    property alias cfg_showCodes: codesCheck.checked
    property alias cfg_showRooms: roomsCheck.checked
    property alias cfg_roomOwnLine: ownLineCheck.checked
    property alias cfg_showBadge: badgeCheck.checked
    property alias cfg_badgeMinutes: badgeSpin.value
    property alias cfg_showTooltip: tooltipCheck.checked

    // A widget on the desktop has no icon and no pop-up.
    readonly property bool onDesktop: Plasmoid.formFactor === PlasmaCore.Types.Planar
                                      || Plasmoid.formFactor === PlasmaCore.Types.MediaCenter

    readonly property bool inTray: Plasmoid.containment !== null && Plasmoid.containment.pluginName === "org.kde.plasma.systemtray"

    readonly property var arrows: [
        { value: "view", label: i18n("Switch between the list and the week") },
        { value: "tray", label: i18n("Open the hidden tray icons") }
    ]
    readonly property var accents: [
        { value: "system", label: i18n("Plasma's accent colour") },
        { value: "clementine", label: i18n("Clementine") },
        { value: "ocean", label: i18n("Ocean") },
        { value: "sage", label: i18n("Sage") },
        { value: "rose", label: i18n("Rose") },
        { value: "violet", label: i18n("Violet") }
    ]

    readonly property bool weekView: cfg_view === "week" || (cfg_view === "" && !onDesktop)
    readonly property var weekends: [
        { value: "line", label: i18n("A thin line") },
        { value: "show", label: i18n("Like other days") },
        { value: "hide", label: i18n("Hidden") }
    ]
    readonly property var freeHours: [
        { value: "band", label: i18n("A narrow band") },
        { value: "show", label: i18n("Like other hours") }
    ]

    Kirigami.FormLayout {
        QQC2.ComboBox {
            Kirigami.FormData.label: i18n("View:")
            model: [i18n("List of the next classes"), i18n("Week")]
            currentIndex: page.weekView ? 1 : 0
            onActivated: page.cfg_view = currentIndex === 1 ? "week" : "list"
        }
        Hint {
            text: page.inTray && page.cfg_arrow === "view"
                ? i18n("The arrow at the top left of the pop-up changes this too.")
                : i18n("The button at the top of the widget changes this too. For both at once, add the widget to the desktop twice.")
        }
        QQC2.ComboBox {
            visible: page.inTray
            Kirigami.FormData.label: i18n("Arrow at the top left:")
            model: page.arrows
            textRole: "label"
            valueRole: "value"
            currentIndex: Math.max(0, (page.arrows || []).findIndex(a => a.value === page.cfg_arrow))
            onActivated: page.cfg_arrow = currentValue
        }
        Hint {
            visible: page.inTray
            text: i18n("From a class or the list of everything hidden, it always goes back to the timetable. Plasma shows the arrow only when some tray icons are hidden. Without it, a button switches the view.")
        }

        QQC2.SpinBox {
            id: weekDaysSpin
            visible: page.weekView
            Kirigami.FormData.label: i18n("Days to show, from today:")
            from: 1
            to: 7
        }
        QQC2.CheckBox {
            id: weekNextCheck
            visible: page.weekView
            Kirigami.FormData.label: i18n("When they have no classes:")
            text: i18n("Open on the next classes")
        }
        QQC2.ComboBox {
            visible: page.weekView
            Kirigami.FormData.label: i18n("Weekend days without classes:")
            model: page.weekends
            textRole: "label"
            valueRole: "value"
            currentIndex: Math.max(0, (page.weekends || []).findIndex(w => w.value === page.cfg_weekend))
            onActivated: page.cfg_weekend = currentValue
        }
        Hint {
            visible: page.weekView
            text: i18n("A Saturday or Sunday with a class is always shown. A hidden day still counts as one of the days to show.")
        }
        QQC2.ComboBox {
            visible: page.weekView
            Kirigami.FormData.label: i18n("Free hours between classes:")
            model: page.freeHours
            textRole: "label"
            valueRole: "value"
            currentIndex: Math.max(0, (page.freeHours || []).findIndex(h => h.value === page.cfg_freeHours))
            onActivated: page.cfg_freeHours = currentValue
        }
        Hint {
            visible: page.weekView
            text: i18n("Two hours or more that are free on all the days shown. Click the band to open them.")
        }

        QQC2.ComboBox {
            id: daysCombo
            visible: !page.weekView
            Kirigami.FormData.label: i18n("Days with classes to show:")
            model: [i18n("Automatic"), "1", "2", "3", "4", "5"]
        }
        Hint {
            visible: !page.weekView && daysCombo.currentIndex === 0
            text: !page.onDesktop && fitAllCheck.checked
                ? i18n("Automatic shows up to five days, because the pop-up may grow to fit them.")
                : i18n("Automatic shows two days, and more if they fit.")
        }

        QQC2.CheckBox {
            id: codesCheck
            Kirigami.FormData.label: i18n("Course codes:")
            text: i18n("Show them after the names, such as MATH1234-3001")
        }
        Hint {
            text: page.weekView
                ? i18n("In the title and the hover text. The boxes of the week are too small for them. The details of a class always have the code.")
                : i18n("Without them, the details of a class still have the code. Two courses that would look the same keep theirs.")
        }
        QQC2.CheckBox {
            id: roomsCheck
            Kirigami.FormData.label: i18n("Rooms:")
            text: i18n("Show the room of each class")
        }
        QQC2.CheckBox {
            id: ownLineCheck
            visible: !page.weekView
            enabled: roomsCheck.checked
            text: i18n("On its own line, under the course")
        }
        QQC2.CheckBox {
            id: ctrlClickCheck
            Kirigami.FormData.label: i18n("Hidden classes:")
            text: i18n("Ctrl+Click anywhere in the widget shows or hides them")
        }
        Hint {
            text: i18n("The eye button at the top of the widget does the same. It appears when something is hidden.")
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        QQC2.ComboBox {
            Kirigami.FormData.label: i18n("Highlight colour:")
            model: page.accents
            textRole: "label"
            valueRole: "value"
            currentIndex: Math.max(0, (page.accents || []).findIndex(a => a.value === page.cfg_accent))
            onActivated: page.cfg_accent = currentValue
        }
        Hint {
            text: i18n("For days, times and the class that is on now. Days a week or more ahead always have a different colour.")
        }

        RowLayout {
            Kirigami.FormData.label: i18n("Text size:")
            QQC2.Slider {
                id: scaleSlider
                from: 70
                to: 150
                stepSize: 5
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label { text: scaleSlider.value + "%" }
        }

        RowLayout {
            visible: !page.weekView
            Kirigami.FormData.label: i18n("Space between classes:")
            QQC2.Slider {
                id: classSpacingSlider
                from: 0
                to: 16
                stepSize: 1
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label { text: i18n("%1 px", classSpacingSlider.value) }
        }

        RowLayout {
            visible: !page.weekView
            Kirigami.FormData.label: i18n("Extra space between days:")
            QQC2.Slider {
                id: daySpacingSlider
                from: 0
                to: 24
                stepSize: 1
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label { text: i18n("%1 px", daySpacingSlider.value) }
        }

        Item {
            visible: !page.onDesktop
            Kirigami.FormData.isSection: true
        }

        QQC2.CheckBox {
            id: badgeCheck
            visible: !page.onDesktop
            Kirigami.FormData.label: i18n("On the icon:")
            text: i18n("Countdown to the next class, and NOW during it")
        }
        QQC2.SpinBox {
            id: badgeSpin
            visible: !page.onDesktop
            enabled: badgeCheck.checked
            Kirigami.FormData.label: i18n("Countdown starts, minutes before a class:")
            from: 5
            to: 720
            stepSize: 5
            editable: true
        }

        QQC2.CheckBox {
            id: tooltipCheck
            visible: !page.onDesktop
            Kirigami.FormData.label: i18n("When the mouse is over the icon:")
            text: i18n("Show a box with the next classes")
        }

        QQC2.CheckBox {
            id: fitAllCheck
            visible: !page.onDesktop
            Kirigami.FormData.label: i18n("Pop-up height:")
            text: i18n("Fit all classes, up to the height of the screen")
        }
        RowLayout {
            Kirigami.FormData.label: i18n("Maximum height:")
            visible: !page.onDesktop
            QQC2.Slider {
                id: heightSlider
                enabled: !fitAllCheck.checked
                from: 12
                to: 60
                stepSize: 1
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            }
            QQC2.Label { text: i18n("about %1 lines", heightSlider.value) }
        }

        Hint {
            topPadding: Kirigami.Units.largeSpacing * 2
            text: i18n("Calendars and courses are shared by all Turku Classes widgets. All other options are for this widget only.")
        }
    }
}
