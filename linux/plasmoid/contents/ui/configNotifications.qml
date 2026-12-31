import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM

KCM.SimpleKCM {
    property alias cfg_notifyEnabled: notifyCheck.checked
    property alias cfg_notifyMinutes: notifySpin.value
    property alias cfg_notifyChanges: changesCheck.checked

    Kirigami.FormLayout {
        QQC2.CheckBox {
            id: notifyCheck
            Kirigami.FormData.label: i18n("Notify:")
            text: i18n("Before each class")
        }
        QQC2.SpinBox {
            id: notifySpin
            Kirigami.FormData.label: i18n("Minutes before a class:")
            enabled: notifyCheck.checked
            from: 1
            to: 120
            editable: true
        }
        QQC2.CheckBox {
            id: changesCheck
            text: i18n("When a class is moved, added or cancelled, or its room changes")
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        Hint {
            text: i18n("Notifications are only for what is marked as My classes, and never for hidden courses and classes. Cancelled and all-day classes give no reminder.\n\nWith several Turku Classes widgets you get each notification once. If their minutes differ, the earliest reminder counts. To stop notifications, turn them off in every widget.")
        }
    }
}
