import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "code/tools.js" as Tools

// Add a course from a UTU / Åbo Akademi study-guide link, or by pasting its timetable.
Kirigami.Dialog {
    id: dialog

    required property var runner
    signal added(string message)

    property var offerings: []
    property string chosen: ""
    property bool busy: false
    readonly property bool linkMode: tabs.currentIndex === 0

    title: i18n("Add course")
    preferredWidth: Kirigami.Units.gridUnit * 32
    padding: Kirigami.Units.largeSpacing
    standardButtons: Kirigami.Dialog.Cancel

    customFooterActions: [
        Kirigami.Action {
            text: i18n("Add")
            icon.name: "list-add"
            enabled: !dialog.busy && (dialog.linkMode
                ? dialog.chosen !== ""
                : nameField.text.trim() !== "" && pasteArea.text.trim() !== "")
            onTriggered: dialog.linkMode ? dialog.addLink() : dialog.addPasted()
        }
    ]

    onOpened: {
        message.visible = false;
        busy = false;
    }
    onClosed: {
        linkField.text = "";
        offerings = [];
        chosen = "";
        nameField.text = "";
        pasteArea.text = "";
        showAs.text = "";
    }

    function fail(text) {
        busy = false;
        message.type = Kirigami.MessageType.Error;
        message.text = Tools.plain(text);
        message.visible = true;
    }

    function find() {
        busy = true;
        message.visible = false;
        offerings = [];
        chosen = "";
        runner.run(["offerings", "--json", "--", linkField.text.trim()], (code, out, err) => {
            busy = false;
            const r = Tools.parse(code, out, err);
            if (r.error)
                return fail(r.error);
            offerings = r.data.offerings;
            const usable = offerings.filter(o => o.upcoming > 0);
            if (usable.length === 1)
                chosen = usable[0].realisation_id;
            const also = r.data.also_checked ? " " + r.data.also_checked : "";
            if (offerings.length === 0)
                fail(i18n("This course has no published classes right now.") + also);
            else if (usable.length === 0)
                fail(i18n("No upcoming class times are published for this course. If you have them from somewhere else, use Paste timetable.") + also);
        });
    }

    function addLink() {
        busy = true;
        const args = ["add-link", "--json", "--offering", chosen];
        if (showAs.text.trim() !== "")
            args.push("--name", showAs.text.trim());
        args.push("--", linkField.text.trim());
        runner.run(args, (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error)
                return fail(r.error);
            busy = false;
            dialog.added(i18np("Added %2: %1 class to come.", "Added %2: %1 classes to come.", r.data.upcoming, r.data.title));
            dialog.close();
        });
    }

    function addPasted() {
        busy = true;
        runner.run(["paste", "--json", "--name", nameField.text.trim(), "--text", pasteArea.text], (code, out, err) => {
            const r = Tools.parse(code, out, err);
            if (r.error)
                return fail(r.error);
            busy = false;
            dialog.added(r.data.replaced
                ? i18np("Replaced %2: %1 class to come.", "Replaced %2: %1 classes to come.", r.data.upcoming, r.data.title)
                : i18np("Added %2: %1 class to come.", "Added %2: %1 classes to come.", r.data.upcoming, r.data.title));
            dialog.close();
        });
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.TabBar {
            id: tabs
            Layout.fillWidth: true
            onCurrentIndexChanged: message.visible = false
            QQC2.TabButton { text: i18n("Course link") }
            QQC2.TabButton { text: i18n("Paste timetable") }
        }

        Kirigami.InlineMessage {
            id: message
            Layout.fillWidth: true
            visible: false
        }

        // Course link
        ColumnLayout {
            visible: dialog.linkMode
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: i18n("Open the course in the University of Turku (opas.peppi.utu.fi) or Åbo Akademi (studiehandboken.abo.fi) study guide and copy its address. Changes to the class times show up by themselves.")
            }
            RowLayout {
                Layout.fillWidth: true
                QQC2.TextField {
                    id: linkField
                    Layout.fillWidth: true
                    placeholderText: "https://opas.peppi.utu.fi/en/course/…"
                    inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                    onAccepted: if (text.trim() !== "") dialog.find()
                }
                QQC2.Button {
                    text: i18n("Find")
                    icon.name: "edit-find"
                    enabled: linkField.text.trim() !== "" && !dialog.busy
                    onClicked: dialog.find()
                }
            }

            QQC2.BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                visible: dialog.busy
                running: visible
            }

            QQC2.Label {
                visible: dialog.offerings.length > 0
                Layout.topMargin: Kirigami.Units.smallSpacing
                text: i18n("Choose the one you attend:")
                font.bold: true
            }

            QQC2.ScrollView {
                visible: dialog.offerings.length > 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(contentHeight, Kirigami.Units.gridUnit * 14)
                QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

                ColumnLayout {
                    width: parent.width
                    spacing: 0
                    QQC2.ButtonGroup { id: offeringGroup }
                    Repeater {
                        model: dialog.offerings
                        delegate: QQC2.ItemDelegate {
                            id: offeringRow
                            required property var modelData
                            Layout.fillWidth: true
                            enabled: modelData.upcoming > 0
                            onClicked: dialog.chosen = modelData.realisation_id
                            contentItem: RowLayout {
                                spacing: Kirigami.Units.largeSpacing
                                QQC2.RadioButton {
                                    Layout.alignment: Qt.AlignTop
                                    QQC2.ButtonGroup.group: offeringGroup
                                    checked: dialog.chosen === offeringRow.modelData.realisation_id
                                    onClicked: dialog.chosen = offeringRow.modelData.realisation_id
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: offeringRow.modelData.name || offeringRow.modelData.code
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                    }
                                    QQC2.Label {
                                        readonly property var o: offeringRow.modelData
                                        Layout.fillWidth: true
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                        text: [o.code, o.university,
                                               o.upcoming > 0
                                                   ? i18np("%1 class to come", "%1 classes to come", o.upcoming)
                                                     + (o.first ? " · " + Tools.date(o.first) + " – " + Tools.date(o.last) : "")
                                                   : (o.first ? i18n("finished") : i18n("no published classes")),
                                               o.teachers.join(", ")].filter(x => x).join("  ·  ")
                                    }
                                }
                            }
                        }
                    }
                }
            }

            RowLayout {
                visible: dialog.chosen !== ""
                Layout.fillWidth: true
                QQC2.Label { text: i18n("Name in the timetable:") }
                QQC2.TextField {
                    id: showAs
                    Layout.fillWidth: true
                    placeholderText: {
                        const o = dialog.offerings.find(x => x.realisation_id === dialog.chosen);
                        return o ? o.course : "";
                    }
                }
            }
        }

        // Pasted timetable
        ColumnLayout {
            visible: !dialog.linkMode
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: i18n("Write one class per line: date (day.month.year), start and end time, and the room if you want. The weekday can be in front. Pasting again with the same course name replaces its earlier classes.")
            }
            QQC2.TextField {
                id: nameField
                Layout.fillWidth: true
                placeholderText: i18n("Course name")
            }
            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 10
                QQC2.TextArea {
                    id: pasteArea
                    placeholderText: "tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium\nto 03.09.2026 10:15-11:45 Agora 102"
                    font.family: "monospace"
                    wrapMode: TextEdit.NoWrap
                }
            }
        }
    }
}
