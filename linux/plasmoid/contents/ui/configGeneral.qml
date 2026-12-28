import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kcmutils as KCM
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as P5Support
import "code/tools.js" as Tools

KCM.SimpleKCM {
    id: page

    property alias cfg_timezone: tzField.text
    property alias cfg_command: commandField.text

    property var status: null
    property bool working: false
    property string zoneError: ""

    P5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        property var callbacks: ({})
        onNewData: (source, data) => {
            const cb = callbacks[source];
            delete callbacks[source];
            disconnectSource(source);
            if (cb)
                cb(data["exit code"], data["stdout"], data["stderr"]);
        }
        function run(args, cb) {
            const c = Tools.command(page.cfg_command, args);
            callbacks[c] = cb;
            connectSource(c);
        }
    }

    function loadStatus() {
        exec.run(["status", "--json", "--offline"], (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error) {
                message.type = Kirigami.MessageType.Error;
                message.text = r.error;
                message.visible = true;
            } else {
                page.status = r.data;
            }
        });
    }

    function say(type, text) {
        message.type = type;
        message.text = text;
        message.visible = true;
    }

    // The widget reloads now, and so does this page.
    function changed() {
        try {
            Plasmoid.configuration.coursesRevision = Plasmoid.configuration.coursesRevision + 1;
        } catch (e) {
            // The widget picks the change up within a minute anyway.
        }
        loadStatus();
    }

    // Runs a command that changes the calendars. `failed` gets the error instead of the page's message.
    function change(args, done, failed) {
        working = true;
        message.visible = false;
        exec.run(args, (code, out, err) => {
            working = false;
            const r = Tools.parse(code, out, err);
            let error = r.error || "";
            if (!error && r.data.ok === false)
                error = r.data.status && r.data.status.last_error ? r.data.status.last_error : i18n("Update failed");
            if (error)
                failed ? failed(error) : say(Kirigami.MessageType.Error, error);
            else if (done)
                done(r.data);
            changed();
        });
    }

    function saved(data) {
        say(Kirigami.MessageType.Positive, i18np("%2: %1 class ahead.", "%2: %1 classes ahead.", data.sessions, data.name));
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

    // An unknown time zone would stop the whole widget, so say it here already.
    function checkZone() {
        const zone = tzField.text.trim();
        if (zone === "") {
            zoneError = "";
            return;
        }
        exec.run(["status", "--json", "--offline", "--tz", zone], (code, out, err) => {
            if (zone === tzField.text.trim())
                zoneError = Tools.parse(code, out, err).error || "";
        });
    }

    Timer {
        id: zoneDelay
        interval: 400
        onTriggered: page.checkZone()
    }

    Component.onCompleted: loadStatus()

    Kirigami.FormLayout {
        Kirigami.InlineMessage {
            id: message
            Layout.fillWidth: true
            visible: false
            showCloseButton: true
        }

        QQC2.Label {
            Kirigami.FormData.label: i18n("Calendars:")
            visible: !page.status
            text: i18n("Checking…")
        }

        // The first calendar: just a place for the link.
        RowLayout {
            Kirigami.FormData.label: i18n("Calendar link:")
            visible: page.status !== null && page.calendars.length === 0
            QQC2.TextField {
                id: urlField
                Layout.fillWidth: true
                Layout.minimumWidth: Kirigami.Units.gridUnit * 18
                placeholderText: i18n("https://… or webcal://…")
                inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                onAccepted: saveButton.clicked()
            }
            QQC2.Button {
                id: saveButton
                text: i18n("Save link")
                icon.name: "document-save"
                enabled: urlField.text.trim() !== "" && !page.working
                onClicked: page.change(["set-url", "--json", urlField.text.trim()], data => { urlField.text = ""; page.saved(data); })
            }
        }

        ColumnLayout {
            Kirigami.FormData.label: page.calendars.length > 1 ? i18n("Calendars:") : i18n("Calendar:")
            Kirigami.FormData.labelAlignment: Qt.AlignTop
            visible: page.calendars.length > 0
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
                            onClicked: { removeDialog.calendar = entry.modelData; removeDialog.open(); }
                        }
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 26
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        font: Kirigami.Theme.smallFont
                        color: entry.modelData.last_error ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.disabledTextColor
                        text: entry.modelData.last_error ? i18n("Could not update: %1", entry.modelData.last_error)
                            : [entry.modelData.host,
                               i18np("%1 class ahead", "%1 classes ahead", entry.modelData.sessions),
                               entry.modelData.last_success ? i18n("updated %1", Tools.when(entry.modelData.last_success)) : ""].filter(t => t !== "").join("  ·  ")
                    }
                }
            }

            RowLayout {
                visible: page.severalSources && page.status.has_courses
                QQC2.Label {
                    text: i18n("Courses I added")
                    font.bold: true
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 11
                }
                Look {
                    calendarId: "added"
                    colour: page.status ? page.status.added_look.colour : ""
                    mine: !page.status || page.status.added_look.mine
                }
            }
        }

        Hint {
            visible: page.severalSources
            text: i18n("Reminders and the countdown use only the calendars marked as My classes. The others are just shown, in lighter text.")
        }

        RowLayout {
            visible: page.calendars.length > 0
            QQC2.Button {
                text: i18n("Add another calendar…")
                icon.name: "list-add"
                enabled: page.status !== null && !page.working && page.calendars.length < page.status.max_calendars
                onClicked: linkDialog.show(null)
            }
            QQC2.Button {
                text: i18n("Refresh")
                icon.name: "view-refresh"
                enabled: !page.working
                onClicked: page.change(["refresh", "--json"], data => page.say(Kirigami.MessageType.Positive,
                    i18np("Timetable updated: %1 class ahead.", "Timetable updated: %1 classes ahead.", data.sessions)))
            }
        }
        QQC2.BusyIndicator {
            visible: page.working
            running: visible
            implicitHeight: Kirigami.Units.iconSizes.medium
            implicitWidth: implicitHeight
        }

        Hint {
            text: i18n("Use the calendar subscription link (.ics) from your school's timetable service. It is tried first and saved only if it works, for all Turku Classes widgets on this computer. Only you can read it, and it is never shown in full.")
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        QQC2.TextField {
            id: tzField
            Kirigami.FormData.label: i18n("Show times in time zone:")
            placeholderText: page.status ? i18n("Same as this computer (%1)", page.status.timezone) : i18n("Same as this computer")
            Layout.minimumWidth: Kirigami.Units.gridUnit * 18
            onTextChanged: zoneDelay.restart()
        }
        QQC2.Label {
            visible: page.zoneError !== ""
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 26
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            color: Kirigami.Theme.negativeTextColor
            text: i18n("This can't be used: %1. Write it like Europe/Helsinki, or leave it empty.", page.zoneError)
        }

        QQC2.TextField {
            id: commandField
            Kirigami.FormData.label: i18n("Turku Classes program:")
            placeholderText: "todayclasses"
            Layout.minimumWidth: Kirigami.Units.gridUnit * 18
        }
        Hint {
            text: i18n("The program reads the timetable for the widget. Change this only if it is installed somewhere else.")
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
            const args = calendar ? ["set-calendar", "--json", calendar.id] : ["add-calendar", "--json", link];
            if (calendar && link !== "")
                args.push("--link", link);
            if (name !== "")
                args.push("--name", name);
            error = "";
            page.change(args, data => {
                linkDialog.close();
                if (link !== "")
                    page.saved(data);
            }, e => error = e);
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
        id: removeDialog
        property var calendar: null
        title: i18n("Remove calendar?")
        subtitle: calendar ? i18n("“%1” and its timetable will be removed from this computer. You need its link to add it again.", calendar.name) : ""
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18n("Remove")
                icon.name: "edit-delete-remove"
                onTriggered: {
                    removeDialog.close();
                    page.change(["remove-calendar", "--json", removeDialog.calendar.id]);
                }
            }
        ]
    }
}
