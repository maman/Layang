pragma ComponentBehavior: Bound
import QtQuick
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
            next[account.key] = JSON.parse(gmailSettings.filters(account.key))
        filters = next
    }

    function setFilters(key, list) {
        const next = Object.assign({}, filters)
        next[key] = list
        filters = next
    }

    function remove(owner, filter) {
        mailbox.delete_filter(owner.key, filter.id, 0)
    }

    Connections {
        target: mailbox
        function onUpdate(json) {
            const e = JSON.parse(json)
            if (e.type === "filterChange" && e.op) {
                page.setFilters(e.account, (page.filters[e.account] ?? []).filter(f => f.id !== e.id))
                applicationWindow().showPassiveNotification(qsTr("Filter deleted"), "short", qsTr("Undo"),
                    () => mailbox.delete_filter(e.account, e.id, e.op))
            } else if (e.type === "filtersUpdated" || e.type === "filterChange") {
                page.reload()
            } else if (e.type === "filterError") {
                page.reload()
                applicationWindow().showPassiveNotification(qsTr("Gmail did not confirm the filter change."))
            }
        }
    }

    // Stores the editor's fields as a Gmail filter resource.
    function save(data) {
        const owner = accounts.find(a => a.key === data.account)
        if (!owner)
            return
        const label = owner.labels.find(f => !f.icon && f.name === data.applyLabelName)
        const categories = {}
        categories[qsTr("Updates")] = "CATEGORY_UPDATES"
        categories[qsTr("Forums")] = "CATEGORY_FORUMS"
        categories[qsTr("Promotions")] = "CATEGORY_PROMOTIONS"
        categories[qsTr("Social")] = "CATEGORY_SOCIAL"
        const criteria = {}
        if (data.from) criteria.from = data.from
        if (data.to) criteria.to = data.to
        if (data.subject) criteria.subject = data.subject
        if (data.hasWords) criteria.query = data.hasWords
        if (data.doesNotHave) criteria.negatedQuery = data.doesNotHave
        if (data.hasAttachment) criteria.hasAttachment = true
        const add = []
        const remove = []
        if (data.skipInbox) remove.push("INBOX")
        if (data.markAsRead) remove.push("UNREAD")
        if (data.star) add.push("STARRED")
        if (data.applyLabel && label) add.push(label.id)
        if (data.neverSpam) remove.push("SPAM")
        if (data.categorizeAs && categories[data.category]) add.push(categories[data.category])
        const action = {addLabelIds: add, removeLabelIds: remove}
        if (data.forward) action.forward = data.forward
        const list = (filters[owner.key] ?? []).slice()
        const filter = {id: data.id || "local-" + Date.now(), criteria: criteria, action: action}
        const index = list.findIndex(f => f.id === filter.id)
        if (index >= 0)
            list[index] = filter
        else
            list.push(filter)
        setFilters(owner.key, list)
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
                                    display: QQC2.AbstractButton.IconOnly
                                    QQC2.ToolTip.text: text
                                    QQC2.ToolTip.visible: hovered
                                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                                    onClicked: page.editRequested(section.modelData, row.modelData)
                                }
                                QQC2.ToolButton {
                                    icon.name: "edit-delete"
                                    text: qsTr("Delete Filter")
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
