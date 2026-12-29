import QtQuick

// Ctrl+click shows or hides the hidden courses, like the eye button.
TapHandler {
    acceptedModifiers: Qt.ControlModifier
    onTapped: root.toggleHidden()
}
