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
