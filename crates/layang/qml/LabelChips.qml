// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as Kirigami

Row {
    id: chips
    required property var labels
    property bool woken: false
    property string attachment: ""
    spacing: 4
    clip: true
    Repeater {
        model: {
            const items = chips.labels.slice()
            if (chips.woken)
                items.unshift({ name: qsTr("Snoozed"), icon: "clock" })
            if (chips.attachment)
                items.push({ name: chips.attachment, icon: "mail-attachment" })
            return items
        }
        Rectangle {
            id: chip
            required property var modelData
            readonly property bool hasIcon: !!modelData.icon
            height: 21
            width: Math.min(190, caption.implicitWidth + caption.x + 8)
            color: hasIcon ? caption.palette.button : Qt.alpha(modelData.tint, 0.16)
            border.color: hasIcon ? Qt.alpha(Kirigami.Theme.textColor, 0.25) : Qt.alpha(modelData.tint, 0.55)
            radius: 4
            Rectangle {
                visible: !chip.hasIcon
                anchors.verticalCenter: parent.verticalCenter
                x: 8
                width: 7
                height: 7
                radius: 2
                color: chip.modelData.tint || "transparent"
            }
            Kirigami.Icon {
                visible: chip.hasIcon
                anchors.verticalCenter: parent.verticalCenter
                x: 8
                width: 13
                height: 13
                source: chip.modelData.icon || ""
                isMask: true
                color: source === "clock" ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
            }
            QQC.Label {
                id: caption
                anchors.verticalCenter: parent.verticalCenter
                x: chip.hasIcon ? 26 : 20
                width: Math.max(0, parent.width - x - 7)
                textFormat: Text.PlainText
                text: chip.modelData.name
                font.pixelSize: 12
                elide: Text.ElideRight
            }
        }
    }
}
