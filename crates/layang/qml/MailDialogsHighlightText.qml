// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

Item {
    id: root
    property string text: ""
    property string query: ""
    property color color: palette.windowText
    property int pixelSize: 13

    readonly property string needle: query.trim()
    readonly property int matchAt: needle.length > 0 ? text.toLowerCase().indexOf(needle.toLowerCase()) : -1
    readonly property string before: matchAt >= 0 ? text.slice(0, matchAt) : text
    readonly property string match: matchAt >= 0 ? text.slice(matchAt, matchAt + needle.length) : ""
    readonly property string after: matchAt >= 0 ? text.slice(matchAt + needle.length) : ""

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight
    clip: true

    Row {
        id: row
        spacing: 0
        QQC.Label {
            visible: root.before.length > 0
            text: root.before
            textFormat: Text.PlainText
            color: root.color
            font.pixelSize: root.pixelSize
        }
        Rectangle {
            visible: root.match.length > 0
            width: matchLabel.implicitWidth + 2
            height: matchLabel.implicitHeight
            radius: 2
            color: Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.3)
            QQC.Label {
                id: matchLabel
                anchors.centerIn: parent
                text: root.match
                textFormat: Text.PlainText
                color: root.color
                font.pixelSize: root.pixelSize
            }
        }
        QQC.Label {
            visible: root.after.length > 0
            text: root.after
            textFormat: Text.PlainText
            color: root.color
            font.pixelSize: root.pixelSize
        }
    }
}
