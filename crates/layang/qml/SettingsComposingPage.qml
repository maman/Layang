import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page

    property bool narrow: false
    property int undoSendSeconds: 5
    signal action(string name, var data)

    readonly property var delayValues: [5, 10, 20, 30]
    readonly property var delayLabels: [
        qsTr("5 seconds"),
        qsTr("10 seconds"),
        qsTr("20 seconds"),
        qsTr("30 seconds")
    ]

    function delayIndex() {
        const index = delayValues.indexOf(undoSendSeconds)
        return index >= 0 ? index : 0
    }

    onUndoSendSecondsChanged: undoSendCombo.currentIndex = delayIndex()

    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth
    contentHeight: contentRoot.height
    QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    background: Rectangle {
        color: Kirigami.Theme.backgroundColor
    }

    Item {
        id: contentRoot
        width: page.availableWidth
        height: column.implicitHeight + 4 + (page.narrow ? 14 : 18)

        ColumnLayout {
            id: column
            x: Math.round((parent.width - width) / 2)
            y: 4
            width: Math.min(parent.width - 2 * (page.narrow ? 10 : 18), 540)
            spacing: 0

            SettingsSectionHeader {
                text: qsTr("Sending")
            }

            SettingsCard {
                FormCard.FormComboBoxDelegate {
                    id: undoSendCombo
                    Layout.fillWidth: true
                    text: qsTr("Undo send delay")
                    description: qsTr("How long the Sending… notification keeps Undo before the message goes out.")
                    model: page.delayLabels
                    Component.onCompleted: currentIndex = page.delayIndex()
                    onActivated: index => {
                        page.action("setSetting", {
                            key: "undoSendSeconds",
                            value: page.delayValues[index]
                        })
                        Qt.callLater(() => {
                            undoSendCombo.currentIndex = page.delayIndex()
                        })
                    }
                }
            }
        }
    }
}
