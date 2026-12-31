// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

// Settings › Filters (screen 68): each account's Gmail filters in one card,
// with Edit, Delete and New Filter…. Delete acts at once and offers Undo.
QQC2.ScrollView {
    id: page

    property bool narrow: false
    property var accounts: []
    // Filters by account key, each a Gmail filter resource {id, criteria, action}.
    property var filters: ({})

    signal editRequested(var owner, var filter)

    function reload() {
        const next = {}
        for (const account of accounts)
            next[account.key] = JSON.parse(GmailSettings.filters(account.key))
        filters = next
    }

    function remove(owner, filter) {
        Mailbox.edit_setting(owner.key, JSON.stringify({kind: "delete", id: filter.id}))
    }

    function matchText(c) {
        const parts = []
        if (c.from) parts.push(qsTr("from %1").arg(c.from))
        if (c.to) parts.push(qsTr("to %1").arg(c.to))
        if (c.subject) parts.push(qsTr("subject has “%1”").arg(c.subject))
        if (c.query) parts.push(qsTr("has “%1”").arg(c.query))
        if (c.negatedQuery) parts.push(qsTr("doesn't have “%1”").arg(c.negatedQuery))
        if (c.hasAttachment) parts.push(qsTr("has an attachment"))
        const text = parts.join(", ")
        return text.charAt(0).toUpperCase() + text.slice(1)
    }

    function actionText(owner, a) {
        const add = a.addLabelIds ?? []
        const remove = a.removeLabelIds ?? []
        const categories = {CATEGORY_UPDATES: qsTr("Updates"), CATEGORY_FORUMS: qsTr("Forums"),
            CATEGORY_PROMOTIONS: qsTr("Promotions"), CATEGORY_SOCIAL: qsTr("Social")}
        const parts = []
        if (remove.includes("INBOX")) parts.push(qsTr("Skip the Inbox"))
        if (remove.includes("UNREAD")) parts.push(qsTr("Mark as read"))
        for (const id of add) {
            const label = owner.labels.find(f => f.id === id && !f.icon)
            if (label) parts.push(qsTr("Label %1").arg(label.name))
        }
        if (add.includes("STARRED")) parts.push(qsTr("Star it"))
        if (remove.includes("SPAM")) parts.push(qsTr("Never send to Spam"))
        for (const id of add) {
            if (categories[id]) parts.push(qsTr("Categorize as %1").arg(categories[id]))
        }
        if (a.forward) parts.push(qsTr("Forward to %1").arg(a.forward))
        return parts.join(" · ")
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
                readonly property var rows: page.filters[modelData.key] ?? []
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
                            Layout.fillWidth: true
                            spacing: 0

                            FormCard.FormDelegateSeparator { visible: row.index > 0 }

                            RowLayout {
                                Layout.fillWidth: true
                                Layout.leftMargin: 14
                                Layout.rightMargin: 10
                                Layout.topMargin: 10
                                Layout.bottomMargin: 10
                                spacing: 6

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: page.matchText(row.modelData.criteria ?? {})
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }
                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: page.actionText(section.modelData, row.modelData.action ?? {})
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        color: Kirigami.Theme.disabledTextColor
                                        font.pixelSize: 12
                                    }
                                }

                                QQC2.ToolButton {
                                    icon.name: "document-edit"
                                    text: qsTr("Edit Filter")
                                    enabled: !row.modelData.pending
                                    display: QQC2.AbstractButton.IconOnly
                                    QQC2.ToolTip.text: text
                                    QQC2.ToolTip.visible: hovered
                                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                                    onClicked: page.editRequested(section.modelData, row.modelData)
                                }
                                QQC2.ToolButton {
                                    icon.name: "edit-delete"
                                    text: qsTr("Delete Filter")
                                    enabled: !row.modelData.pending
                                    display: QQC2.AbstractButton.IconOnly
                                    QQC2.ToolTip.text: text
                                    QQC2.ToolTip.visible: hovered
                                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                                    onClicked: page.remove(section.modelData, row.modelData)
                                }
                            }
                        }
                    }

                    FormCard.FormDelegateSeparator { visible: section.rows.length > 0 }

                    QQC2.Button {
                        Layout.margins: 12
                        icon.name: "list-add"
                        text: qsTr("New Filter…")
                        onClicked: page.editRequested(section.modelData, {})
                    }
                }
            }
        }
    }
}
