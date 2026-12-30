// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

QQC.Switch {
    id: root
    implicitWidth: 34
    implicitHeight: 18
    padding: 0
    contentItem: null
    background: null
    indicator: Item {
        anchors.fill: parent
        Rectangle {
            id: track
            anchors.fill: parent
            radius: 9
            color: root.checked ? palette.highlight : Qt.alpha(palette.windowText, 0.22)
            border.width: root.visualFocus ? 1 : 0
            border.color: palette.highlight
        }
        Rectangle {
            x: root.checked ? 18 : 2
            y: 3
            width: 14
            height: 14
            radius: 7
            color: Qt.rgba(0, 0, 0, 0.18)
        }
        Rectangle {
            x: root.checked ? 18 : 2
            y: 2
            width: 14
            height: 14
            radius: 7
            color: "white"
            Behavior on x {
                NumberAnimation { duration: 120; easing.type: Easing.OutCubic }
            }
        }
    }
}
