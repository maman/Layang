// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: root
    property int checkState: Qt.Unchecked
    property bool muted: false

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color frame: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)

    implicitWidth: 16
    implicitHeight: 16
    opacity: muted ? 0.45 : 1

    Rectangle {
        anchors.fill: parent
        radius: 3
        color: root.checkState === Qt.Unchecked ? palette.base : palette.highlight
        border.width: 1
        border.color: root.checkState === Qt.Unchecked ? root.frame : palette.highlight
    }
    Kirigami.Icon {
        visible: root.checkState === Qt.Checked
        anchors.centerIn: parent
        source: "checkmark-symbolic"
        color: palette.highlightedText
        implicitWidth: 12
        implicitHeight: 12
    }
    Rectangle {
        visible: root.checkState === Qt.PartiallyChecked
        anchors.centerIn: parent
        width: 8
        height: 2
        radius: 1
        color: palette.highlightedText
    }
}
