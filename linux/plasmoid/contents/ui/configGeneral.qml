import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import "code/tools.js" as Tools

// The calendars, and below them every upcoming course from them and added by hand. Everything
// but the time zone works at once: the widgets notice it from the program's files.
KCM.SimpleKCM {
    id: page

    property string cfg_timezone

    property var status: null
    property var courses: []
    property var hiddenClasses: []   // single ones
    property var checkErrors: ({})   // added course id: why its last study guide check failed
    property string errorText: ""
    property bool loading: true
    property int running: 0
    readonly property bool working: running > 0

    Runner {
        id: exec
    }

    function load() {
        exec.run(["status", "--json", "--offline"], (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error)
                say(Kirigami.MessageType.Error, r.error);
            else
                status = r.data;
        });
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

    // Runs a command that changes something. `failed` gets the error instead of the page's message.
    function change(args, done, failed, link) {
        running += 1;
        message.visible = false;
        const answer = (code, out, err) => {
            running -= 1;
            const r = Tools.parse(code, out, err);
            let error = r.error || "";
            if (!error && r.data.ok === false)
                error = r.data.status && r.data.status.last_error ? r.data.status.last_error : i18n("Update failed");
            if (error)
                failed ? failed(error) : say(Kirigami.MessageType.Error, error);
            else if (done)
                done(r.data);
            load();
        };
        link ? exec.runWithLink(args, link, answer) : exec.run(args, answer);
    }

    function say(type, text) {
        message.type = type;
        message.text = Tools.plain(text);
        message.visible = true;
    }

    function saved(data) {
        say(Kirigami.MessageType.Positive, i18np("%2: %1 class ahead.", "%2: %1 classes ahead.", data.sessions, data.name));
    }

    function setHidden(course, hide) {
        change([hide ? "hide" : "show", "--json", "--calendar", course.calendar, "--", course.title]);
    }

    function showClass(entry) {
        change(["show", "--at", String(entry.start_ts), "--json", "--", entry.title]);
    }

    function originText(c) {
        if (c.origin === "link")
            return i18n("added from the study guide");
        if (c.origin === "pasted")
            return i18n("added by pasting");
        return calendars.length > 1 ? c.calendar_name : "";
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

    readonly property var calendars: status ? status.calendars : []
    // With a single calendar there is nothing to tell apart.
    readonly property bool severalSources: calendars.length > 1 || (calendars.length > 0 && status.has_courses)
    readonly property var colours: [
        { value: "none", label: i18n("No colour") },
        { value: "blue", label: i18n("Blue") },
        { value: "violet", label: i18n("Violet") },
        { value: "green", label: i18n("Green") },
        { value: "rose", label: i18n("Rose") },
        { value: "teal", label: i18n("Teal") }
    ]

    // Colour and "My classes" of a calendar, or of the courses added by hand.
    component Look: RowLayout {
        id: look
        property string calendarId
        property string colour
        property bool mine
        spacing: Kirigami.Units.largeSpacing

        Rectangle {
            implicitWidth: 4
            implicitHeight: colourBox.implicitHeight * 0.8
            radius: 2
            color: Tools.calendarColour(look.colour, Kirigami.ColorUtils.brightnessForColor(Kirigami.Theme.backgroundColor) === Kirigami.ColorUtils.Dark)
        }
        QQC2.ComboBox {
            id: colourBox
            Layout.preferredWidth: Kirigami.Units.gridUnit * 7
            model: page.colours
            textRole: "label"
            valueRole: "value"
            enabled: !page.working
            currentIndex: Math.max(0, page.colours.findIndex(c => c.value === look.colour))
            onActivated: page.change(["set-calendar", "--json", look.calendarId, "--colour", currentValue])
            Accessible.name: i18n("Colour")
        }
        QQC2.CheckBox {
            text: i18n("My classes")
            enabled: !page.working
            checked: look.mine
            onToggled: page.change(["set-calendar", "--json", look.calendarId, "--mine", checked ? "yes" : "no"])
        }
    }

    // Places instead of hours from UTC, which would be wrong after the clocks change.
    property string savedZone: ""
    readonly property var zones: [
        { value: "", label: status ? i18n("Same as this computer (%1)", status.timezone) : i18n("Same as this computer") },
        { value: "Europe/Helsinki", label: i18n("Helsinki") },
        { value: "Europe/Stockholm", label: i18n("Stockholm, Berlin, Paris") },
        { value: "Europe/London", label: i18n("London") },
        { value: "Europe/Istanbul", label: i18n("Istanbul") },
        { value: "Asia/Kolkata", label: i18n("Delhi") },
        { value: "Asia/Shanghai", label: i18n("Beijing") },
        { value: "Asia/Tokyo", label: i18n("Tokyo, Seoul") },
        { value: "Australia/Sydney", label: i18n("Sydney") },
        { value: "America/New_York", label: i18n("New York") },
        { value: "America/Los_Angeles", label: i18n("Los Angeles") }
    ]

    Component.onCompleted: {
        savedZone = cfg_timezone.trim();
        load();
    }

    header: ColumnLayout {
        spacing: 0
        RowLayout {
            Layout.margins: Kirigami.Units.largeSpacing
            QQC2.Button {
                text: i18n("Add course…")
                icon.name: "list-add"
                onClicked: addDialog.open()
            }
            QQC2.Button {
                visible: page.calendars.length > 0
                text: i18n("Add calendar…")
                icon.name: "view-calendar-day"
                enabled: !page.working && page.status !== null && page.calendars.length < page.status.max_calendars
                onClicked: linkDialog.show(null)
            }
            Item {
                Layout.fillWidth: true
            }
            QQC2.BusyIndicator {
                visible: page.working
                running: visible
                implicitHeight: Kirigami.Units.iconSizes.smallMedium
                implicitWidth: implicitHeight
            }
            QQC2.Button {
                visible: page.calendars.length > 0
                text: i18n("Refresh")
                icon.name: "view-refresh"
                enabled: !page.working
                onClicked: page.change(["refresh", "--json"], data => page.say(Kirigami.MessageType.Positive,
                    i18np("Timetable updated: %1 class ahead.", "Timetable updated: %1 classes ahead.", data.sessions)))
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
            id: message
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.smallSpacing
            visible: false
            showCloseButton: true
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        // The first calendar: just a place for the link.
        ColumnLayout {
            visible: page.status !== null && page.calendars.length === 0
            Layout.margins: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            QQC2.Label {
                text: i18n("Calendar link:")
            }
            RowLayout {
                QQC2.TextField {
                    id: urlField
                    Layout.fillWidth: true
                    placeholderText: i18n("https://… or webcal://…")
                    inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                    onAccepted: if (saveButton.enabled) saveButton.clicked()
                }
                QQC2.Button {
                    id: saveButton
                    text: i18n("Save link")
                    icon.name: "document-save"
                    enabled: urlField.text.trim() !== "" && !page.working
                    onClicked: page.change(["set-url", "--json"], data => { urlField.text = ""; page.saved(data); }, null, urlField.text.trim())
                }
            }
            Hint {
                text: i18n("Use the calendar subscription link (.ics) from your school's timetable service. It is tried first and saved only if it works, for all Turku Classes widgets on this computer. Only you can read it, and it is never shown in full.")
            }
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: page.calendars.length > 0
            text: i18n("Calendars")
        }
        ColumnLayout {
            visible: page.calendars.length > 0
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.largeSpacing

            Repeater {
                model: page.calendars
                delegate: ColumnLayout {
                    id: entry
                    required property var modelData
                    spacing: 0

                    RowLayout {
                        QQC2.Label {
                            text: entry.modelData.name
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font.bold: true
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 11
                        }
                        Look {
                            visible: page.severalSources || entry.modelData.colour !== "" || !entry.modelData.mine
                            calendarId: entry.modelData.id
                            colour: entry.modelData.colour
                            mine: entry.modelData.mine
                        }
                        QQC2.ToolButton {
                            icon.name: "document-edit"
                            display: QQC2.AbstractButton.IconOnly
                            text: i18n("Change name or link")
                            enabled: !page.working
                            QQC2.ToolTip.text: text
                            QQC2.ToolTip.visible: hovered
                            onClicked: linkDialog.show(entry.modelData)
                        }
                        QQC2.ToolButton {
                            icon.name: "edit-delete-remove"
                            display: QQC2.AbstractButton.IconOnly
                            text: i18n("Remove this calendar")
                            enabled: !page.working
                            QQC2.ToolTip.text: text
                            QQC2.ToolTip.visible: hovered
                            onClicked: { removeCalendarDialog.calendar = entry.modelData; removeCalendarDialog.open(); }
                        }
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 26
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        font: Kirigami.Theme.smallFont
                        color: entry.modelData.last_error || entry.modelData.warning ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.disabledTextColor
                        text: entry.modelData.last_error ? i18n("Could not update: %1", entry.modelData.last_error)
                            : entry.modelData.warning ? entry.modelData.warning + "."
                            : [entry.modelData.host,
                               i18np("%1 class ahead", "%1 classes ahead", entry.modelData.sessions),
                               entry.modelData.last_success ? i18n("updated %1", Tools.when(entry.modelData.last_success)) : ""].filter(t => t !== "").join("  ·  ")
                    }
                }
            }

            // They are in no calendar, so their names say which ones they are.
            ColumnLayout {
                visible: page.severalSources && page.status.has_courses
                spacing: 0
                RowLayout {
                    QQC2.Label {
                        text: i18n("Courses added separately")
                        elide: Text.ElideRight
                        font.bold: true
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 11
                    }
                    Look {
                        calendarId: "added"
                        colour: page.status ? page.status.added_look.colour : ""
                        mine: !page.status || page.status.added_look.mine
                    }
                }
                QQC2.Label {
                    readonly property var added: page.courses.filter(c => c.added_id)
                    Layout.fillWidth: true
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 26
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    text: added.map(c => c.title).join(", ") + "  ·  "
                        + i18np("%1 class ahead", "%1 classes ahead", added.reduce((n, c) => n + c.sessions, 0))
                }
            }
            Hint {
                visible: page.severalSources
                text: i18n("Reminders and the countdown use only the calendars marked as My classes. The others are just shown, in lighter text.")
            }
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            text: i18n("Courses")
        }
        Hint {
            visible: page.courses.length > 0
            Layout.leftMargin: Kirigami.Units.largeSpacing
            text: i18n("Untick a course to hide it, also from notifications. Courses you added disappear after their last class.")
        }
        Repeater {
            model: page.courses
            delegate: QQC2.ItemDelegate {
                id: entry
                required property var modelData
                Layout.fillWidth: true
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
                            removeCourseDialog.course = entry.modelData;
                            removeCourseDialog.open();
                        }
                    }
                }
            }
        }
        QQC2.Label {
            visible: !page.loading && page.courses.length === 0
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            color: page.errorText ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
            text: page.errorText || i18n("No upcoming courses yet.")
        }

        // A hidden course is unticked above.
        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: page.hiddenClasses.length > 0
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

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            text: i18n("Time zone")
        }
        RowLayout {
            Layout.leftMargin: Kirigami.Units.largeSpacing
            QQC2.Label {
                text: i18n("Show times as in:")
            }
            QQC2.ComboBox {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 18
                textRole: "label"
                valueRole: "value"
                // One written by hand in an earlier version stays in the list.
                model: page.zones.some(z => z.value === page.savedZone) ? page.zones : page.zones.concat({ value: page.savedZone, label: page.savedZone })
                currentIndex: model.findIndex(z => z.value === page.cfg_timezone.trim())
                onActivated: page.cfg_timezone = currentValue
                Accessible.name: i18n("Time zone")
            }
        }
    }

    // Adds a calendar, or changes the name or link of one.
    Kirigami.Dialog {
        id: linkDialog
        property var calendar: null
        property string error: ""
        function show(c) {
            calendar = c;
            error = "";
            nameField.text = c ? c.name : "";
            linkField.text = "";
            open();
            (c ? nameField : linkField).forceActiveFocus();
        }
        function save() {
            const link = linkField.text.trim(), name = nameField.text.trim();
            const args = calendar ? ["set-calendar", "--json", calendar.id] : ["add-calendar", "--json"];
            if (name !== "")
                args.push("--name", name);
            error = "";
            page.change(args, data => {
                linkDialog.close();
                if (link !== "")
                    page.saved(data);
            }, e => error = e, link);
        }
        title: calendar ? i18n("Change calendar") : i18n("Add another calendar")
        preferredWidth: Kirigami.Units.gridUnit * 26
        padding: Kirigami.Units.largeSpacing
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: linkDialog.calendar ? i18n("Save") : i18n("Add")
                icon.name: linkDialog.calendar ? "document-save" : "list-add"
                enabled: !page.working && (linkDialog.calendar ? nameField.text.trim() !== "" : linkField.text.trim() !== "")
                onTriggered: linkDialog.save()
            }
        ]
        ColumnLayout {
            QQC2.Label {
                text: linkDialog.calendar ? i18n("New link (leave empty to keep the old one):") : i18n("Calendar link:")
            }
            QQC2.TextField {
                id: linkField
                Layout.fillWidth: true
                placeholderText: i18n("https://… or webcal://…")
                inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
            }
            QQC2.Label {
                text: linkDialog.calendar ? i18n("Name:") : i18n("Name (optional):")
            }
            QQC2.TextField {
                id: nameField
                Layout.fillWidth: true
                placeholderText: i18n("For example Turku AMK, or whose calendar it is")
            }
            QQC2.Label {
                Layout.fillWidth: true
                visible: text !== ""
                text: page.working ? i18n("Trying the link…") : linkDialog.error
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: page.working ? Kirigami.Theme.disabledTextColor : Kirigami.Theme.negativeTextColor
            }
        }
    }

    Kirigami.PromptDialog {
        id: removeCalendarDialog
        property var calendar: null
        title: i18n("Remove calendar?")
        QQC2.Label {
            text: removeCalendarDialog.calendar ? i18n("“%1” and its timetable will be removed from this computer. You need its link to add it again.", removeCalendarDialog.calendar.name) : ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18n("Remove")
                icon.name: "edit-delete-remove"
                onTriggered: {
                    removeCalendarDialog.close();
                    page.change(["remove-calendar", "--json", removeCalendarDialog.calendar.id]);
                }
            }
        ]
    }

    Kirigami.PromptDialog {
        id: removeCourseDialog
        property var course: null
        title: i18n("Remove course?")
        QQC2.Label {
            text: removeCourseDialog.course ? i18n("“%1” will be removed from Turku Classes. You can add it again later.", removeCourseDialog.course.title) : ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18n("Remove")
                icon.name: "edit-delete-remove"
                onTriggered: {
                    const id = removeCourseDialog.course.added_id;
                    removeCourseDialog.close();
                    page.change(["remove", "--json", "--", id]);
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
                onTriggered: {
                    importDialog.close();
                    page.change(["import", "--json", "--text", codeField.text.trim()], data => page.say(Kirigami.MessageType.Positive, data.message));
                }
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
            page.load();
        }
    }
}
