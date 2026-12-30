// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: root
    required property var dialog
    property string title: ""
    property bool showCloseButton: true
    property bool warning: false
    property bool separator: false

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)

    implicitWidth: row.implicitWidth
    implicitHeight: 48

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: root.warning ? 22 : 18
        anchors.rightMargin: root.warning ? 18 : 12
        anchors.topMargin: root.warning ? 18 : 12
        anchors.bottomMargin: root.warning ? 8 : 10
        spacing: 8

        Kirigami.Icon {
            visible: root.warning
            source: "data-warning"
            implicitWidth: 22
            implicitHeight: 22
            Layout.alignment: Qt.AlignVCenter
        }
        QQC.Label {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            text: root.title
            textFormat: Text.PlainText
            color: palette.windowText
            font.pixelSize: 17
            elide: Text.ElideRight
            maximumLineCount: 1
        }
        QQC.ToolButton {
            id: closeButton
            visible: root.showCloseButton
            Layout.alignment: Qt.AlignVCenter
            implicitWidth: 26
            implicitHeight: 26
            padding: 5
            contentItem: Kirigami.Icon {
                source: "window-close"
                isMask: true
                color: closeButton.palette.windowText
            }
            text: qsTr("Close")
            Accessible.name: qsTr("Close")
            background: Rectangle {
                radius: 4
                color: closeButton.hovered || closeButton.pressed ? Qt.alpha(palette.highlight, 0.14) : "transparent"
                border.width: closeButton.visualFocus ? 1 : 0
                border.color: palette.highlight
            }
            onClicked: {
                if (root.dialog)
                    root.dialog.reject()
            }
        }
    }
    Rectangle {
        visible: root.separator
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: root.divider
    }
}
