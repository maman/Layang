// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

QQC.Button {
    id: root
    property bool primary: false
    property string iconName: ""

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color frame: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)

    function mix(a, b, part) {
        return Qt.rgba(a.r * part + b.r * (1 - part),
                       a.g * part + b.g * (1 - part),
                       a.b * part + b.b * (1 - part), 1)
    }

    implicitHeight: 30
    font.pixelSize: 13
    leftPadding: 10
    rightPadding: 10
    topPadding: 0
    bottomPadding: 0
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    Accessible.name: text

    icon.name: ""
    background: Item {
        Rectangle {
            anchors.fill: parent
            anchors.topMargin: 1
            radius: 5
            color: Qt.rgba(0, 0, 0, root.dark ? 0.16 : 0.06)
        }
        Rectangle {
            id: face
            anchors.fill: parent
            radius: 5
            color: root.primary ? root.mix(palette.highlight, palette.button, 0.22) : palette.button
            border.width: 1
            border.color: root.primary || root.visualFocus ? palette.highlight : root.frame
            Rectangle {
                visible: root.primary
                anchors.fill: parent
                anchors.margins: 1
                radius: 4
                color: "transparent"
                border.width: 1
                border.color: palette.highlight
            }
            Rectangle {
                anchors.fill: parent
                radius: 5
                color: Qt.alpha(palette.windowText, root.pressed ? 0.14 : root.hovered ? 0.05 : 0)
            }
        }
    }
    contentItem: Item {
        implicitWidth: row.implicitWidth
        implicitHeight: row.implicitHeight
        RowLayout {
            id: row
            anchors.centerIn: parent
            spacing: 6
            Kirigami.Icon {
                visible: root.iconName.length > 0
                source: root.iconName
                color: palette.buttonText
                implicitWidth: 16
                implicitHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }
            QQC.Label {
                text: root.text
                textFormat: Text.PlainText
                color: palette.buttonText
                font: root.font
                elide: Text.ElideRight
                maximumLineCount: 1
                Accessible.ignored: true
            }
        }
    }
}
