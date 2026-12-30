pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

// Settings › Signatures (screen 69): one row per send-as alias, grouped by
// account, showing the start of its Gmail signature. Edit… opens screen 27.
QQC2.ScrollView {
    id: page

    property bool narrow: false
    property var accounts: []
    // Signature HTML by account key, then by address.
    property var signatures: ({})

    signal editRequested(var owner, var aliases, int index)

    function reload() {
        const next = {}
        for (const account of accounts)
            next[account.key] = JSON.parse(gmailSettings.signatures(account.key))
        signatures = next
    }

    function setSignature(key, email, html) {
        const next = Object.assign({}, signatures)
        next[key] = Object.assign({}, next[key] ?? {})
        next[key][email] = html
        signatures = next
    }

    function aliases(account) {
        const primary = account.aliases.find(a => a.email === account.email) ?? {email: account.email, name: ""}
        return [primary].concat(account.aliases.filter(a => a.email !== account.email))
    }

    // The signature's first two lines as plain text.
    function summary(html) {
        const text = String(html ?? "").replace(/<br\s*\/?>|<\/p>|<\/div>/gi, "\n").replace(/<[^>]*>/g, "")
            .replace(/&nbsp;/g, " ").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&")
        return text.split("\n").map(l => l.trim()).filter(l => l.length > 0).slice(0, 2).join(" · ")
    }

    onAccountsChanged: reload()
    onVisibleChanged: if (visible) reload()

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
            model: page.accounts

            ColumnLayout {
                id: section
                required property var modelData
                readonly property var rows: page.aliases(modelData)
                Layout.fillWidth: true
                spacing: 0

                SettingsSectionHeader {
                    text: section.modelData.displayName
                    textFormat: Text.PlainText
                }

                SettingsCard {
                    Repeater {
                        model: section.rows

                        ColumnLayout {
                            id: row
                            required property var modelData
                            required property int index
                            readonly property string summary: page.summary((page.signatures[section.modelData.key] ?? {})[modelData.email])
                            Layout.fillWidth: true
                            spacing: 0

                            FormCard.FormDelegateSeparator { visible: row.index > 0 }

                            RowLayout {
                                Layout.fillWidth: true
                                Layout.leftMargin: 14
                                Layout.rightMargin: 12
                                Layout.topMargin: 10
                                Layout.bottomMargin: 10
                                spacing: 10

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: row.modelData.name ? row.modelData.name + " <" + row.modelData.email + ">" : row.modelData.email
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: row.summary || qsTr("No signature")
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                        color: Kirigami.Theme.disabledTextColor
                                        font.pixelSize: 12
                                    }
                                }

                                QQC2.Button {
                                    icon.name: "document-edit"
                                    text: qsTr("Edit…")
                                    Accessible.name: qsTr("Edit signature for %1").arg(row.modelData.email)
                                    onClicked: page.editRequested(section.modelData, section.rows, row.index)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
