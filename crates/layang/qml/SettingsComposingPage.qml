// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page

    property bool narrow: false
    property var senders: []
    property int defaultSender: 0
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
                    Layout.fillWidth: true
                    text: qsTr("Default sending account")
                    description: qsTr("New messages from All Inboxes and other combined views start from this address. In one account's views they start from that account, and you can always change From while writing.")
                    model: page.senders.map(s => s.name ? s.name + " <" + s.email + ">" : s.email)
                    currentIndex: page.defaultSender
                    onActivated: index => page.action("setSetting", {key: "sender", value: page.senders[index].id})
                }
                FormCard.FormDelegateSeparator {}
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
