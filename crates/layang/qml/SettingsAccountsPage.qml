import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page

    property bool narrow: false
    property string account: ""
    property var accounts: []
    signal action(string name, var data)

    function accountTitle(account) {
        if (!account)
            return ""
        if (account.name && account.email)
            return account.name + " <" + account.email + ">"
        return account.name || account.email || ""
    }

    function accountDescription(account) {
        if (!account)
            return ""
        let parts = []
        if (account.kind)
            parts.push(account.kind)
        if (account.email && account.name)
            parts.push(account.email)
        if (account.needsSignIn)
            parts.push(qsTr("Sign-in needed"))
        return parts.join(" · ")
    }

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
                text: qsTr("Accounts")
            }

            SettingsCard {
                Repeater {
                    model: page.accounts

                    Item {
                        id: accountRow
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: rowLayout.implicitHeight + 20

                        RowLayout {
                            id: rowLayout
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            anchors.topMargin: 10
                            anchors.bottomMargin: 10
                            spacing: 12

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    text: page.accountTitle(accountRow.modelData)
                                    elide: Text.ElideRight
                                }
                                QQC2.Label {
                                    Layout.fillWidth: true
                                    visible: text.length > 0
                                    textFormat: Text.PlainText
                                    text: page.accountDescription(accountRow.modelData)
                                    color: Kirigami.Theme.disabledTextColor
                                    elide: Text.ElideRight
                                }
                            }

                            Kirigami.Icon {
                                visible: !!(accountRow.modelData?.needsSignIn)
                                source: "warning"
                                color: Kirigami.Theme.neutralTextColor
                                implicitWidth: 16
                                implicitHeight: 16
                                Layout.alignment: Qt.AlignVCenter
                            }
                        }

                        Rectangle {
                            visible: accountRow.index < page.accounts.length - 1
                            anchors.bottom: parent.bottom
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            height: 1
                            color: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
                        }
                    }
                }

                QQC2.Label {
                    visible: page.accounts.length === 0
                    Layout.fillWidth: true
                    Layout.margins: 14
                    text: qsTr("No accounts added yet.")
                    color: Kirigami.Theme.disabledTextColor
                    wrapMode: Text.Wrap
                }

                FormCard.FormDelegateSeparator {}

                FormCard.AbstractFormDelegate {
                    Layout.fillWidth: true
                    onClicked: page.action("manageAccounts", {
                        account: page.account
                    })

                    contentItem: RowLayout {
                        spacing: 12

                        Kirigami.Icon {
                            source: "user"
                            implicitWidth: 16
                            implicitHeight: 16
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            text: qsTr("Manage Accounts…")
                            wrapMode: Text.Wrap
                        }
                    }
                }
            }
        }
    }
}
