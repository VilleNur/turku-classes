import QtQuick

// On top of everything, but takes only Ctrl+clicks: they show or hide what is hidden, like the eye
// button. Not a TapHandler, which gets nothing from a scroll area inside Plasma's desktop.
MouseArea {
    signal toggled()
    enabled: root.cfg.ctrlClick
    onPressed: mouse => mouse.accepted = (mouse.modifiers & Qt.ControlModifier) !== 0
    onClicked: toggled()
    onDoubleClicked: toggled()
}
