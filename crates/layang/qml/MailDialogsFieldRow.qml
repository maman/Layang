// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

Item {
    id: root
    default property alias fieldData: fieldSlot.data
    property string label: ""
    property bool compact: false
    property bool alignTop: false

    readonly property Item field: fieldSlot.children.length > 0 ? fieldSlot.children[0] : null

    implicitWidth: 500
    implicitHeight: 8 + (compact ? labelLabel.implicitHeight + 6 + fieldSlot.height
                                : Math.max(labelLabel.implicitHeight, fieldSlot.height)) + 8

    QQC.Label {
        id: labelLabel
        x: 18
        y: root.compact ? 8
         : root.alignTop ? 10
         : 8 + Math.round((fieldSlot.height - implicitHeight) / 2)
        width: root.compact ? root.width - 36 : 130
        text: root.label
        textFormat: Text.PlainText
        lineHeight: 1.17
        color: palette.windowText
        font.pixelSize: 13
        elide: Text.ElideRight
        maximumLineCount: 1
    }

    Item {
        id: fieldSlot
        x: root.compact ? 18 : 160
        y: root.compact ? 8 + labelLabel.implicitHeight + 6 : 8
        width: root.width - x - 18
        height: root.field ? root.field.implicitHeight : 0
    }
}
