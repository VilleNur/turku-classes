import QtQuick
import org.kde.plasma.configuration

ConfigModel {
    ConfigCategory {
        name: i18n("Timetable")
        icon: "view-calendar-day"
        source: "configGeneral.qml"
    }
    ConfigCategory {
        name: i18n("Courses")
        icon: "view-list-details"
        source: "configCourses.qml"
    }
    ConfigCategory {
        name: i18n("Appearance")
        icon: "preferences-desktop-color"
        source: "configAppearance.qml"
    }
    ConfigCategory {
        name: i18n("Notifications")
        icon: "preferences-desktop-notification"
        source: "configNotifications.qml"
    }
}
