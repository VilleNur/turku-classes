import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import org.kde.plasma.plasmoid
import "code/tools.js" as Tools

// Every upcoming course, from the calendars and added by hand.
// Unticking hides a course at once; added courses can be removed.
KCM.ScrollViewKCM {
    id: page

    property string cfg_command
    property var courses: []
    property var hiddenClasses: []   // single ones
    property var checkErrors: ({})   // added course id: why its last study guide check failed
    property string errorText: ""
    property bool loading: true
    readonly property bool severalCalendars: new Set(courses.filter(c => !c.added_id).map(c => c.calendar)).size > 1

    Runner {
        id: exec
        program: page.cfg_command
    }

    function load() {
        exec.run(["courses", "--json", "--offline"], (code, out, err) => {
            loading = false;
            const r = Tools.parse(code, out, err);
            errorText = r.error || "";
            const failed = {};
            for (const a of (r.data && r.data.added) || [])
                if (a.check_error)
                    failed[a.id] = a.check_error;
            checkErrors = failed;
            courses = r.data ? r.data.courses : [];
            hiddenClasses = ((r.data && r.data.hidden) || []).filter(h => !h.course);
        });
    }

    // Tells the widget to reload now; this setting is applied immediately.
    function changed() {
        try {
            Plasmoid.configuration.coursesRevision = Plasmoid.configuration.coursesRevision + 1;
        } catch (e) {
            // The widget picks the change up within a minute anyway.
        }
        load();
    }

    function setHidden(course, hide) {
        exec.run([hide ? "hide" : "show", "--json", "--calendar", course.calendar, "--", course.title], () => changed());
    }

    function showClass(entry) {
        exec.run(["show", "--at", String(entry.start_ts), "--json", "--", entry.title], (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error)
                say(Kirigami.MessageType.Error, r.error);
            changed();
        });
    }

    function originText(c) {
        if (c.origin === "link")
            return i18n("added from the study guide");
        if (c.origin === "pasted")
            return i18n("added by pasting");
        return severalCalendars ? c.calendar_name : "";
    }

    function say(type, text) {
        pageMessage.type = type;
        pageMessage.text = Tools.plain(text);
        pageMessage.visible = true;
    }

    // The same added courses, hidden ones and marks on another device.
    function copyCode() {
        exec.run(["export", "--json"], (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error)
                return say(Kirigami.MessageType.Error, r.error);
            clipboard.text = r.data.code;
            clipboard.selectAll();
            clipboard.copy();
            clipboard.text = "";
            say(Kirigami.MessageType.Positive, i18n("Code copied. On the other computer or phone, open the Turku Classes settings and paste it under Other devices."));
        });
    }

    TextEdit {
        id: clipboard
        visible: false
        textFormat: TextEdit.PlainText
    }

    Component.onCompleted: load()

    header: ColumnLayout {
        spacing: 0
        RowLayout {
            Layout.margins: Kirigami.Units.largeSpacing
            QQC2.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: i18n("Untick a course to hide it, also from notifications. Changes here work at once, for all Turku Classes widgets. Courses you added disappear after their last class.")
            }
            QQC2.Button {
                text: i18n("Add course…")
                icon.name: "list-add"
                onClicked: addDialog.open()
            }
            QQC2.Button {
                text: i18n("Other devices")
                icon.name: "smartphone"
                onClicked: deviceMenu.popup(this, 0, height)
                QQC2.Menu {
                    id: deviceMenu
                    QQC2.MenuItem {
                        text: i18n("Copy a code with my courses")
                        icon.name: "edit-copy"
                        onTriggered: page.copyCode()
                    }
                    QQC2.MenuItem {
                        text: i18n("Paste a code from another device…")
                        icon.name: "edit-paste"
                        onTriggered: importDialog.open()
                    }
                }
            }
        }
        Kirigami.InlineMessage {
            id: pageMessage
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.smallSpacing
            visible: false
            showCloseButton: true
        }
    }

    view: ListView {
        id: list
        model: page.courses
        clip: true

        delegate: QQC2.ItemDelegate {
            id: entry
            required property var modelData
            width: ListView.view.width
            onClicked: {
                check.toggle();
                page.setHidden(modelData, !check.checked);
            }

            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing
                QQC2.CheckBox {
                    id: check
                    checked: !entry.modelData.hidden
                    onToggled: page.setHidden(entry.modelData, !checked)
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: entry.modelData.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: entry.modelData.hidden ? Kirigami.Theme.disabledTextColor : Kirigami.Theme.textColor
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: {
                            const e = page.checkErrors[entry.modelData.added_id || ""];
                            return e ? i18n("Could not check for changes: %1", e) : "";
                        }
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Kirigami.Theme.neutralTextColor
                        font: Kirigami.Theme.smallFont
                    }
                }
                QQC2.Label {
                    visible: text !== ""
                    text: page.originText(entry.modelData)
                    textFormat: Text.PlainText
                    color: Kirigami.Theme.disabledTextColor
                    font: Kirigami.Theme.smallFont
                }
                QQC2.Label {
                    text: i18np("%1 class left", "%1 classes left", entry.modelData.sessions)
                    color: Kirigami.Theme.disabledTextColor
                }
                QQC2.ToolButton {
                    visible: !!entry.modelData.added_id
                    icon.name: "edit-delete-remove"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18n("Remove this course")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    onClicked: {
                        removeDialog.course = entry.modelData;
                        removeDialog.open();
                    }
                }
            }
        }

        // Single hidden classes. A hidden course is unticked above.
        footer: ColumnLayout {
            width: ListView.view ? ListView.view.width : 0
            visible: page.hiddenClasses.length > 0
            height: visible ? implicitHeight : 0
            spacing: Kirigami.Units.smallSpacing
            Kirigami.ListSectionHeader {
                Layout.fillWidth: true
                text: i18n("Hidden classes")
            }
            Repeater {
                model: page.hiddenClasses
                delegate: RowLayout {
                    id: single
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.largeSpacing
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        QQC2.Label {
                            Layout.fillWidth: true
                            text: single.modelData.title
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                        QQC2.Label {
                            Layout.fillWidth: true
                            text: Tools.hiddenWhen(single.modelData, i18n("All day"))
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: Kirigami.Theme.disabledTextColor
                            font: Kirigami.Theme.smallFont
                        }
                    }
                    QQC2.Button {
                        icon.name: "view-visible-symbolic"
                        text: i18n("Show again")
                        onClicked: page.showClass(single.modelData)
                    }
                }
            }
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: !page.loading && page.courses.length === 0
            icon.name: page.errorText ? "dialog-warning" : "view-calendar-day"
            text: page.errorText ? Tools.plain(page.errorText) : i18n("No upcoming courses yet")
            explanation: page.errorText ? "" : i18n("Save your calendar link under Timetable, or add a course here.")
            helpfulAction: Kirigami.Action {
                icon.name: "list-add"
                text: i18n("Add course…")
                onTriggered: addDialog.open()
            }
        }
    }

    Kirigami.PromptDialog {
        id: removeDialog
        property var course: null
        title: i18n("Remove course?")
        QQC2.Label {
            text: removeDialog.course ? i18n("“%1” will be removed from Turku Classes. You can add it again later.", removeDialog.course.title) : ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18n("Remove")
                icon.name: "edit-delete-remove"
                onTriggered: {
                    const id = removeDialog.course.added_id;
                    removeDialog.close();
                    exec.run(["remove", "--json", "--", id], (code, out, err) => {
                        const r = Tools.parse(code, out, err);
                        if (r.error)
                            page.say(Kirigami.MessageType.Error, r.error);
                        page.changed();
                    });
                }
            }
        ]
    }

    Kirigami.Dialog {
        id: importDialog
        title: i18n("Courses from another device")
        preferredWidth: Kirigami.Units.gridUnit * 26
        padding: Kirigami.Units.largeSpacing
        standardButtons: Kirigami.Dialog.Cancel
        onOpened: { codeField.text = ""; codeField.forceActiveFocus(); }
        customFooterActions: [
            Kirigami.Action {
                text: i18n("Use code")
                icon.name: "dialog-ok-apply"
                enabled: codeField.text.trim() !== ""
                onTriggered: exec.run(["import", "--json", "--text", codeField.text.trim()], (code, out, err) => {
                    importDialog.close();
                    const r = Tools.parse(code, out, err);
                    page.say(r.error ? Kirigami.MessageType.Error : Kirigami.MessageType.Positive, r.error || r.data.message);
                    page.changed();
                })
            }
        ]
        ColumnLayout {
            QQC2.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: i18n("Paste the code you copied on the other device. The courses added there are added here too, and the same classes are hidden and marked as important. Courses you added only here stay.")
            }
            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 7
                QQC2.TextArea {
                    id: codeField
                    wrapMode: TextEdit.WrapAnywhere
                    textFormat: TextEdit.PlainText
                }
            }
        }
    }

    AddCourseDialog {
        id: addDialog
        runner: exec
        onAdded: message => {
            page.say(Kirigami.MessageType.Positive, message);
            page.changed();
        }
    }
}
