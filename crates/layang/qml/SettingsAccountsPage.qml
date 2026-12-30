// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page
    property bool narrow: false
    property var accounts: []
    signal action(string name, var data)

    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth
    contentHeight: column.implicitHeight + 20
    QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    background: Rectangle { color: Kirigami.Theme.backgroundColor }

    ColumnLayout {
        id: column
        width: Math.min(page.availableWidth - 2 * (page.narrow ? 10 : 18), 540)
        x: Math.round((page.availableWidth - width) / 2)
        y: 4
        spacing: 0
        Repeater {
            model: page.accounts.length
            ColumnLayout {
                id: section
                required property int index
                readonly property var account: page.accounts[index]
                Layout.fillWidth: true
                spacing: 0
                SettingsSectionHeader {
                    text: section.account.displayName
                    textFormat: Text.PlainText
                }
                Kirigami.InlineMessage {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 8
                    visible: section.account.needsConsent ?? false
                    text: qsTr("Allow Layang to use your contacts and calendar.")
                    actions: [Kirigami.Action {
                        text: qsTr("Allow")
                        onTriggered: page.action("allowContacts", section.account)
                    }]
                }
                SettingsCard {
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.margins: 12
                        RowLayout {
                            QQC2.Label { text: qsTr("Name") }
                            QQC2.TextField {
                                Layout.fillWidth: true
                                Accessible.name: qsTr("Name for %1").arg(section.account.email)
                                placeholderText: section.account.email
                                text: section.account.localName ?? ""
                                onEditingFinished: {
                                    if (text.trim() !== (section.account.localName ?? ""))
                                        page.action("renameAccount", {account: section.account.key, name: text.trim()})
                                }
                            }
                        }
                        QQC2.Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: qsTr("Optional. Shown in the sidebar and page titles instead of the address.")
                            color: Kirigami.Theme.disabledTextColor
                        }
                    }
                    FormCard.FormDelegateSeparator {}
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.margins: 10
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            QQC2.Label { text: qsTr("Gmail address") }
                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: section.account.email
                                color: Kirigami.Theme.disabledTextColor
                                elide: Text.ElideMiddle
                            }
                        }
                        QQC2.Button {
                            text: qsTr("Remove Account…")
                            onClicked: page.action("removeAccount", section.account)
                        }
                    }
                    FormCard.FormDelegateSeparator { visible: !section.account.needsConsent }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.margins: 14
                        spacing: 12
                        visible: !section.account.needsConsent
                        QQC2.Label { text: qsTr("What Layang can do"); font.bold: true }
                        Repeater {
                            model: [
                                {title: qsTr("Read, send and organize mail"), allowed: true},
                                {title: qsTr("Contact photos and address suggestions"), allowed: section.account.contacts && section.account.otherContacts,
                                 reason: section.account.contacts ? qsTr("Other Contacts wasn't allowed. Suggestions use saved contacts and your mail.")
                                    : section.account.otherContacts ? qsTr("Saved contacts weren't allowed. Suggestions use Other Contacts and your mail.")
                                    : qsTr("Contacts access wasn't allowed. Suggestions use your mail history.")},
                                {title: qsTr("Answer invitations in your calendar"), allowed: section.account.calendar,
                                 reason: qsTr("Calendar access wasn't allowed, so your answers go to the organizer by email.")}
                            ]
                            RowLayout {
                                id: permission
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 12
                                Kirigami.Icon {
                                    Layout.alignment: Qt.AlignTop
                                    implicitWidth: 16; implicitHeight: 16
                                    source: permission.modelData.allowed ? "dialog-ok-apply" : "dialog-close"
                                    color: permission.modelData.allowed ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.disabledTextColor
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: permission.modelData.title
                                        enabled: !!permission.modelData.allowed
                                        wrapMode: Text.Wrap
                                    }
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        visible: !permission.modelData.allowed
                                        text: permission.modelData.reason ?? ""
                                        wrapMode: Text.Wrap
                                        color: Kirigami.Theme.disabledTextColor
                                    }
                                }
                                QQC2.Button {
                                    visible: !permission.modelData.allowed
                                    text: qsTr("Allow…")
                                    onClicked: page.action("allowContacts", section.account)
                                }
                            }
                        }
                    }
                }
            }
        }
        SettingsCard {
            Layout.topMargin: 14
            FormCard.FormButtonDelegate {
                icon.name: "list-add"
                text: qsTr("Add Google Account…")
                onClicked: page.action("addAccount", {})
            }
        }
    }
}
