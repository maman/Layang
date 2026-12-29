pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

Row {
    id: chips
    required property var labels
    spacing: 5
    clip: true
    Repeater {
        model: chips.labels
        Rectangle {
            id: chip
            required property var modelData
            height: 21
            width: Math.min(180, caption.implicitWidth + 27)
            color: Qt.alpha(modelData.tint, 0.14)
            border.color: Qt.alpha(modelData.tint, 0.6)
            radius: 4
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                x: 8
                width: 7
                height: 7
                radius: 2
                color: chip.modelData.tint
            }
            QQC.Label {
                id: caption
                anchors.verticalCenter: parent.verticalCenter
                x: 20
                width: Math.max(0, parent.width - x - 7)
                textFormat: Text.PlainText
                text: chip.modelData.name
                font.pixelSize: 12
                elide: Text.ElideRight
            }
        }
    }
}
