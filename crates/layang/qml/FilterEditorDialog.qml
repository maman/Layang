// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: root

    property string account: ""
    property var labels: []
    property var preview: []
    property int previewCount: -1
    property double previewId: 0
    property string previewState: ""
    property bool previewMore: false
    property bool busy: false
    property string errorText: ""
    property string acceptText: filterId ? qsTr("Save") : qsTr("Create Filter")

    property string fromText: ""
    property string toText: ""
    property string subjectText: ""
    property string hasWords: ""
    property string doesNotHave: ""
    property bool hasAttachment: false

    property bool skipInbox: false
    property bool markAsRead: false
    property bool star: false
    property bool applyLabel: false
    property string applyLabelName: ""
    property bool neverSpam: false
    property bool categorizeAs: false
    property string category: qsTr("Updates")
    // Accepted forwarding addresses, [{email, name}]; Gmail can't add one through the API.
    property var forwardAddresses: []
    property bool forward: false
    property string forwardTo: ""
    property string accountEmail: ""
    property string filterId: ""
    property var original: ({})
    property var _snapshot: null

    signal action(string name, var data)

    readonly property bool compact: width < 600
    readonly property bool hasCriteria: fromText.trim().length > 0
        || toText.trim().length > 0
        || subjectText.trim().length > 0
        || hasWords.trim().length > 0
        || doesNotHave.trim().length > 0
        || hasAttachment
    readonly property color borderColor: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
    readonly property color frameColor: Qt.alpha(Kirigami.Theme.textColor, 0.25)

    readonly property var labelNames: {
        let result = []
        for (let i = 0; i < labels.length; ++i) {
            const item = labels[i]
            result.push(typeof item === "string" ? item : (item.name ?? item.id ?? ""))
        }
        return result
    }
    readonly property var categoryNames: [
        qsTr("Updates"),
        qsTr("Forums"),
        qsTr("Promotions"),
        qsTr("Social")
    ]

    // `owner` is an account from Main's directory: {key, email, labels}.
    function openFor(owner, data) {
        labels = owner ? owner.labels.filter(f => !f.icon && !f.category).map(f => ({id: f.id, name: f.name})) : []
        accountEmail = owner ? owner.email : ""
        forwardAddresses = owner ? JSON.parse(GmailSettings.forwarding(owner.key)) : []
        openWith(Object.assign({}, data, {account: owner ? owner.key : ""}))
    }

    function openWith(data) {
        data = data || {}
        original = data
        const c = data.criteria || {}
        const a = data.action || {}
        filterId = data.id || ""
        account = data.account !== undefined ? String(data.account) : account
        fromText = data.from || c.from || ""
        toText = c.to || ""
        subjectText = c.subject || ""
        hasWords = c.query || ""
        doesNotHave = c.negatedQuery || ""
        hasAttachment = !!c.hasAttachment
        const add = a.addLabelIds || []
        const remove = a.removeLabelIds || []
        skipInbox = remove.includes("INBOX")
        markAsRead = remove.includes("UNREAD")
        star = add.includes("STARRED")
        neverSpam = remove.includes("SPAM")
        const label = labels.find(l => add.includes(l.id))
        applyLabel = !!label
        applyLabelName = label ? label.name : ""
        const categories = {CATEGORY_UPDATES: qsTr("Updates"), CATEGORY_FORUMS: qsTr("Forums"),
            CATEGORY_PROMOTIONS: qsTr("Promotions"), CATEGORY_SOCIAL: qsTr("Social")}
        const categoryId = add.find(id => categories[id] !== undefined)
        categorizeAs = !!categoryId
        category = categoryId ? categories[categoryId] : qsTr("Updates")
        forward = !!a.forward
        forwardTo = a.forward || ""
        preview = data.searchRows ?? []
        open()
    }

    readonly property string previewTitle: {
        if (previewCount < 0)
            return qsTr("Preview")
        if (previewState === "pending" && !previewCount)
            return qsTr("Preview: Searching Gmail…")
        const matches = previewMore ? qsTr("%1+ matching conversations").arg(previewCount)
                      : previewCount === 1 ? qsTr("1 matching conversation")
                      : previewCount ? qsTr("%1 matching conversations").arg(previewCount)
                      : qsTr("No matching conversations")
        if (previewState === "pending")
            return qsTr("Preview: %1 · Searching Gmail…").arg(matches)
        if (previewState === "failed" || previewState === "offline")
            return qsTr("Preview: %1 on this computer").arg(matches)
        return qsTr("Preview: %1").arg(matches)
    }

    function criteriaData() {
        return {
            account: root.account,
            from: root.fromText,
            to: root.toText,
            subject: root.subjectText,
            hasWords: root.hasWords,
            doesNotHave: root.doesNotHave,
            hasAttachment: root.hasAttachment
        }
    }

    function filterData() {
        // Carry through Gmail criteria and actions that this editor doesn't expose.
        const criteria = Object.assign({}, original.criteria, {
            from: fromText || undefined, to: toText || undefined, subject: subjectText || undefined,
            query: hasWords || undefined, negatedQuery: doesNotHave || undefined, hasAttachment: hasAttachment || undefined
        })
        const action = Object.assign({}, original.action)
        const categories = ["CATEGORY_UPDATES", "CATEGORY_FORUMS", "CATEGORY_PROMOTIONS", "CATEGORY_SOCIAL"]
        const add = (action.addLabelIds ?? []).filter(id => id !== "STARRED" && !categories.includes(id) && !labels.some(l => l.id === id))
        const remove = (action.removeLabelIds ?? []).filter(id => !["INBOX", "UNREAD", "SPAM"].includes(id))
        if (skipInbox) remove.push("INBOX")
        if (markAsRead) remove.push("UNREAD")
        if (neverSpam) remove.push("SPAM")
        if (star) add.push("STARRED")
        if (applyLabel) add.push(labels.find(l => l.name === applyLabelName).id)
        if (categorizeAs) add.push(categories[categoryNames.indexOf(category)])
        action.addLabelIds = add.length ? add : undefined
        action.removeLabelIds = remove.length ? remove : undefined
        action.forward = forward && forwardTo ? forwardTo : undefined
        return {account: account, kind: filterId ? "edit" : "create", id: filterId, spec: {criteria, action}}
    }

    function loadFields() {
        fromRow.text = root.fromText
        fromRow.cursorPosition = 0
        toRow.text = root.toText
        toRow.cursorPosition = 0
        subjectRow.text = root.subjectText
        subjectRow.cursorPosition = 0
        hasWordsRow.text = root.hasWords
        hasWordsRow.cursorPosition = 0
        doesNotHaveRow.text = root.doesNotHave
        doesNotHaveRow.cursorPosition = 0
        hasAttachmentRow.checked = root.hasAttachment
        skipRow.checked = root.skipInbox
        readRow.checked = root.markAsRead
        starRow.checked = root.star
        applyLabelRow.checked = root.applyLabel
        applyLabelRow.comboIndex = Math.max(0, root.labelNames.indexOf(root.applyLabelName))
        neverSpamRow.checked = root.neverSpam
        categorizeRow.checked = root.categorizeAs
        categorizeRow.comboIndex = Math.max(0, root.categoryNames.indexOf(root.category))
        forwardRow.checked = root.forward
        Qt.callLater(() => {
            fromRow.cursorPosition = 0
            toRow.cursorPosition = 0
            subjectRow.cursorPosition = 0
            hasWordsRow.cursorPosition = 0
            doesNotHaveRow.cursorPosition = 0
        })
    }

    // Keep Gmail operators and quoted phrases in the two free-form query fields.
    function gmailQuery() {
        const quote = text => '"' + text.trim().replace(/"/g, "") + '"'
        const parts = []
        if (fromText.trim()) parts.push("from:" + quote(fromText))
        if (toText.trim()) parts.push("to:" + quote(toText))
        if (subjectText.trim()) parts.push("subject:" + quote(subjectText))
        if (hasWords.trim()) parts.push(hasWords.trim())
        if (doesNotHave.trim()) parts.push("-(" + doesNotHave.trim() + ")")
        if (hasAttachment) parts.push("has:attachment")
        return parts.join(" ")
    }

    function escapeHtml(text) {
        return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    }

    function previewTime(ms) {
        const date = new Date(ms)
        const now = new Date()
        if (date.toDateString() === now.toDateString())
            return qsTr("Today")
        return Qt.formatDate(date, now - date < 604800000 ? "ddd" : "d MMM")
    }

    function clearPreview() {
        if (previewId) Mailbox.cancel_preview(previewId)
        previewId = 0
        previewState = ""
        previewCount = -1
        previewMore = false
        preview = []
    }

    function criteriaChanged() {
        clearPreview()
        previewTimer.restart()
    }

    title: filterId ? qsTr("Edit Filter") : original.searchQuery ? qsTr("New Filter · %1").arg(accountEmail) : qsTr("New Filter")
    preferredWidth: 720
    showCloseButton: false
    closePolicy: QQC2.Popup.CloseOnEscape
    modal: true

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    onOpened: {
        _snapshot = {
            fromText: fromText,
            toText: toText,
            subjectText: subjectText,
            hasWords: hasWords,
            doesNotHave: doesNotHave,
            hasAttachment: hasAttachment,
            skipInbox: skipInbox,
            markAsRead: markAsRead,
            star: star,
            applyLabel: applyLabel,
            applyLabelName: applyLabelName,
            neverSpam: neverSpam,
            categorizeAs: categorizeAs,
            category: category,
            forward: forward,
            forwardTo: forwardTo
        }
        loadFields()
        if (original.searchQuery)
            previewId = Mailbox.preview(Number(account), original.searchQuery)
        else
            previewTimer.restart()
    }

    onRejected: {
        previewTimer.stop()
        if (_snapshot) {
            fromText = _snapshot.fromText
            toText = _snapshot.toText
            subjectText = _snapshot.subjectText
            hasWords = _snapshot.hasWords
            doesNotHave = _snapshot.doesNotHave
            hasAttachment = _snapshot.hasAttachment
            skipInbox = _snapshot.skipInbox
            markAsRead = _snapshot.markAsRead
            star = _snapshot.star
            applyLabel = _snapshot.applyLabel
            applyLabelName = _snapshot.applyLabelName
            neverSpam = _snapshot.neverSpam
            categorizeAs = _snapshot.categorizeAs
            category = _snapshot.category
            forward = _snapshot.forward
            forwardTo = _snapshot.forwardTo
        }
    }

    onClosed: {
        previewTimer.stop()
        clearPreview()
        _snapshot = null
    }

    background: Kirigami.ShadowedRectangle {
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor
        radius: 7
        border.width: 1
        border.color: root.frameColor
        shadow.size: 28
        shadow.yOffset: 4
        shadow.color: Qt.rgba(0, 0, 0, 0.4)
    }

    QQC2.Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.42)
    }

    header: Item {
        implicitHeight: 48

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 18
            anchors.rightMargin: 12
            spacing: 8

            QQC2.Label {
                Layout.fillWidth: true
                text: root.title
                elide: Text.ElideRight
                font.pixelSize: 17
                textFormat: Text.PlainText
            }

            QQC2.ToolButton {
                icon.name: "window-close-symbolic"
                display: QQC2.AbstractButton.IconOnly
                text: qsTr("Close")
                Accessible.name: text
                flat: true
                implicitWidth: 30
                implicitHeight: 30
                onClicked: root.reject()
            }
        }

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }
    }

    // FormCardDialog's body is the View surface between the Window-coloured
    // header and footer.
    Rectangle {
        id: body
        implicitWidth: 0
        implicitHeight: contentColumn.implicitHeight
        height: implicitHeight
        color: Kirigami.Theme.backgroundColor
        Kirigami.Theme.colorSet: Kirigami.Theme.View
        Kirigami.Theme.inherit: false

        ColumnLayout {
            id: contentColumn
            width: parent.width
            spacing: 0

            GridLayout {
                Layout.fillWidth: true
                columns: root.compact ? 1 : 2
                columnSpacing: 0
                rowSpacing: 0

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 300
                    Layout.alignment: Qt.AlignTop
                    implicitHeight: matchesColumn.implicitHeight
                    color: "transparent"

                    ColumnLayout {
                        id: matchesColumn
                        width: parent.width
                        spacing: 0

                        SectionTitle {
                            text: qsTr("Matches")
                        }

                        FieldRow {
                            id: fromRow
                            label: qsTr("From")
                            placeholder: qsTr("Anyone")
                            compact: root.compact
                            onEdited: {
                                root.fromText = fromRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: toRow
                            label: qsTr("To")
                            placeholder: qsTr("Anyone")
                            compact: root.compact
                            onEdited: {
                                root.toText = toRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: subjectRow
                            label: qsTr("Subject")
                            placeholder: qsTr("Any subject")
                            compact: root.compact
                            onEdited: {
                                root.subjectText = subjectRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: hasWordsRow
                            label: qsTr("Has the Words")
                            placeholder: qsTr("Anything")
                            compact: root.compact
                            onEdited: {
                                root.hasWords = hasWordsRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: doesNotHaveRow
                            label: qsTr("Doesn't Have")
                            placeholder: qsTr("Nothing excluded")
                            compact: root.compact
                            onEdited: {
                                root.doesNotHave = doesNotHaveRow.text
                                root.criteriaChanged()
                            }
                        }

                        ActionRow {
                            id: hasAttachmentRow
                            implicitHeight: root.compact ? 32 : 35
                            text: qsTr("Has attachment")
                            onChanged: {
                                root.hasAttachment = checked
                                root.criteriaChanged()
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 300
                    Layout.alignment: Qt.AlignTop
                    implicitHeight: actionsColumn.implicitHeight
                    color: "transparent"

                    Rectangle {
                        visible: !root.compact
                        width: 1
                        height: parent.height
                        color: root.borderColor
                    }

                    Rectangle {
                        visible: root.compact
                        width: parent.width
                        height: 1
                        color: root.borderColor
                    }

                    ColumnLayout {
                        id: actionsColumn
                        width: parent.width
                        spacing: 0

                        SectionTitle {
                            text: qsTr("Do This")
                        }

                        ActionRow {
                            id: skipRow
                            text: qsTr("Skip the Inbox (archive it)")
                            onChanged: root.skipInbox = checked
                        }

                        ActionRow {
                            id: readRow
                            text: qsTr("Mark as read")
                            onChanged: root.markAsRead = checked
                        }

                        ActionRow {
                            id: starRow
                            text: qsTr("Star it")
                            onChanged: root.star = checked
                        }

                        ActionRow {
                            id: applyLabelRow
                            text: qsTr("Apply the label")
                            showCombo: true
                            comboModel: root.labelNames
                            onChanged: {
                                root.applyLabel = checked
                                if (comboText.length > 0)
                                    root.applyLabelName = comboText
                            }
                            onComboActivated: {
                                root.applyLabel = checked
                                root.applyLabelName = comboText
                            }
                        }

                        ActionRow {
                            id: neverSpamRow
                            text: qsTr("Never send it to Spam")
                            onChanged: root.neverSpam = checked
                        }

                        ActionRow {
                            id: categorizeRow
                            text: qsTr("Categorize as")
                            showCombo: true
                            comboModel: root.categoryNames
                            onChanged: {
                                root.categorizeAs = checked
                                if (comboText.length > 0)
                                    root.category = comboText
                            }
                            onComboActivated: {
                                root.categorizeAs = checked
                                root.category = comboText
                            }
                        }

                        ForwardRow {
                            id: forwardRow
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: root.borderColor
            }

            SectionTitle {
                text: root.previewTitle
                searching: root.previewState === "pending"
                separator: false
                implicitHeight: root.compact ? 48 : 36
            }

            Repeater {
                model: root.preview

                Rectangle {
                    id: previewRow
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    implicitHeight: root.previewRowHeight
                    color: "transparent"

                    Rectangle {
                        anchors.top: parent.top
                        width: parent.width
                        height: 1
                        color: root.borderColor
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 18
                        anchors.rightMargin: 18
                        spacing: 10

                        Avatar {
                            name: previewRow.modelData?.from ?? ""
                            size: 26
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            textFormat: Text.StyledText
                            text: "<b>" + root.escapeHtml(previewRow.modelData?.from ?? "") + "</b> <font color=\"" + Kirigami.Theme.disabledTextColor
                                + "\">· " + root.escapeHtml(previewRow.modelData?.subject ?? "") + "</font>"
                            elide: Text.ElideRight
                            maximumLineCount: 1
                        }

                        QQC2.Label {
                            textFormat: Text.PlainText
                            text: root.previewTime(previewRow.modelData?.time ?? 0)
                            color: Kirigami.Theme.disabledTextColor
                            font.pixelSize: 12
                        }
                    }
                }
            }

            Item {
                // Keep the focused field still as the cache and Gmail return different row counts.
                implicitHeight: (3 - root.preview.length) * root.previewRowHeight
            }

            Kirigami.InlineMessage {
                visible: root.errorText.length > 0
                Layout.fillWidth: true
                Layout.margins: 12
                type: Kirigami.MessageType.Error
                text: root.errorText
            }
        }
    }

    footer: Item {
        implicitHeight: 52

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: root.borderColor
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            anchors.topMargin: 10
            anchors.bottomMargin: 10
            spacing: 6

            QQC2.Label {
                Layout.leftMargin: 6
                Layout.fillWidth: true
                text: qsTr("Saved to Gmail, so it works on new mail on every device")
                color: Kirigami.Theme.disabledTextColor
                font.pixelSize: 12
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }

            MailDialogsButton {
                text: root.acceptText
                primary: true
                Accessible.defaultButton: true
                enabled: root.hasCriteria && !root.busy && (!root.applyLabel || root.labelNames.includes(root.applyLabelName))
                    && (!root.forward || !!root.forwardTo)
                onClicked: root.action("createFilter", root.filterData())
            }

            MailDialogsButton {
                text: qsTr("Cancel")
                onClicked: root.reject()
            }
        }
    }

    readonly property int previewRowHeight: 39

    Timer {
        id: previewTimer
        interval: 250
        onTriggered: {
            if (root.opened && root.hasCriteria)
                root.previewId = Mailbox.preview(Number(root.account), root.gmailQuery())
        }
    }

    Connections {
        target: Mailbox
        function onPreview_ready(id, json) {
            if (id !== root.previewId) return
            const result = JSON.parse(json)
            root.previewState = result.state
            if (result.state !== "failed") {
                root.preview = result.rows
                root.previewCount = result.count
                root.previewMore = result.more
            }
            if (result.state !== "pending") root.previewId = 0
        }
    }

    // The current or hovered menu row, as in the mockup's dropdowns.
    component MenuHighlight: Item {
        property bool active: false
        implicitHeight: 32
        Rectangle {
            visible: parent.active
            anchors.fill: parent
            anchors.leftMargin: 4
            anchors.rightMargin: 4
            radius: 4
            color: Qt.alpha(Kirigami.Theme.highlightColor, 0.2)
            border.width: 1
            border.color: Kirigami.Theme.highlightColor
        }
    }

    component SectionTitle: Rectangle {
        id: sectionTitle
        property alias text: titleLabel.text
        property bool separator: true
        property bool searching: false

        Layout.fillWidth: true
        implicitHeight: 35
        color: root.compact && separator ? Qt.darker(body.color, body.color.hslLightness > 0.5 ? 1.05 : 1.18) : "transparent"

        Spinner {
            x: 18
            anchors.verticalCenter: parent.verticalCenter
            running: sectionTitle.searching
            visible: running
        }

        QQC2.Label {
            id: titleLabel
            x: sectionTitle.searching ? 42 : 18
            width: parent.width - x - 18
            anchors.verticalCenter: parent.verticalCenter
            font.bold: true
            font.pixelSize: 13
            color: Kirigami.Theme.disabledTextColor
            wrapMode: Text.WordWrap
            maximumLineCount: root.compact && !sectionTitle.separator ? 2 : 1
            elide: Text.ElideRight
        }

        Rectangle {
            visible: sectionTitle.separator
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }
    }

    component Check: QQC2.CheckBox {
        id: check
        padding: 0
        spacing: 10
        indicator: MailDialogsCheckIndicator {
            x: check.leftPadding
            y: Math.round((check.height - height) / 2)
            checkState: check.checkState
        }
        contentItem: QQC2.Label {
            leftPadding: check.indicator.width + check.spacing
            text: check.text
            textFormat: Text.PlainText
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
    }

    component FieldRow: Rectangle {
        id: fieldRow

        property string label
        property string placeholder
        property alias text: edit.text
        property alias cursorPosition: edit.cursorPosition
        property bool compact: false
        signal edited()

        Layout.fillWidth: true
        implicitHeight: compact ? fieldGrid.implicitHeight + 12 : 43
        color: "transparent"

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }

        GridLayout {
            id: fieldGrid
            x: 18
            y: fieldRow.compact ? 6 : Math.round((fieldRow.height - 1 - height) / 2)
            width: parent.width - 36
            columns: fieldRow.compact ? 1 : 2
            columnSpacing: 12
            rowSpacing: fieldRow.compact ? 4 : 0

            QQC2.Label {
                Layout.preferredWidth: fieldRow.compact ? -1 : 110
                Layout.fillWidth: fieldRow.compact
                textFormat: Text.PlainText
                text: fieldRow.label
                elide: Text.ElideRight
                wrapMode: Text.Wrap
            }

            QQC2.TextField {
                id: edit
                Layout.fillWidth: true
                placeholderText: fieldRow.placeholder
                onTextEdited: fieldRow.edited()
            }
        }
    }

    component ActionRow: Rectangle {
        id: actionRow

        property string text
        property bool showCombo: false
        property var comboModel: []
        property alias checked: box.checked
        property alias comboText: combo.currentText
        property alias comboIndex: combo.currentIndex

        signal changed()
        signal comboActivated()

        Layout.fillWidth: true
        implicitHeight: showCombo ? 41 : 32
        color: "transparent"

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }

        RowLayout {
            id: actionLayout
            x: 18
            y: Math.round((actionRow.height - 1 - height) / 2)
            width: parent.width - 36
            spacing: 12

            Check {
                id: box
                Layout.fillWidth: true
                text: actionRow.text
                onToggled: actionRow.changed()
            }

            QQC2.ComboBox {
                id: combo
                visible: actionRow.showCombo
                enabled: box.checked
                model: actionRow.comboModel
                Layout.preferredWidth: 140
                Layout.maximumWidth: 180
                onActivated: actionRow.comboActivated()
            }
        }
    }


    // Forward to (screens 64 and 65): only addresses Gmail has accepted, then a
    // link to Gmail's Forwarding settings, because the API can't add one.
    component ForwardRow: Rectangle {
        property alias checked: forwardBox.checked

        Layout.fillWidth: true
        implicitHeight: 41
        color: "transparent"

        RowLayout {
            id: forwardLayout
            x: 18
            y: Math.round((parent.height - height) / 2)
            width: parent.width - 36
            spacing: 12

            Check {
                id: forwardBox
                Layout.fillWidth: true
                text: qsTr("Forward to")
                onToggled: root.forward = checked
            }

            QQC2.Button {
                id: forwardCombo
                Accessible.name: qsTr("Forwarding address")
                Accessible.role: Accessible.ComboBox
                enabled: forwardBox.checked
                Layout.maximumWidth: 220
                leftPadding: 9
                rightPadding: 6
                down: forwardMenu.opened || pressed
                onClicked: forwardMenu.opened ? forwardMenu.close() : forwardMenu.open()
                contentItem: RowLayout {
                    spacing: 6
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: root.forwardTo || qsTr("Choose an address")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 1
                    }
                    Kirigami.Icon {
                        source: "go-down"
                        implicitWidth: 16
                        implicitHeight: 16
                    }
                }

                QQC2.Menu {
                    id: forwardMenu
                    width: Math.min(330, root.width - 24)
                    x: forwardCombo.width - width
                    y: forwardCombo.height + 2
                    topPadding: 4
                    bottomPadding: 4
                    background: Kirigami.ShadowedRectangle {
                        Kirigami.Theme.colorSet: Kirigami.Theme.View
                        Kirigami.Theme.inherit: false
                        implicitWidth: 200
                        color: Kirigami.Theme.backgroundColor
                        radius: 5
                        border.width: 1
                        border.color: root.frameColor
                        shadow.size: 14
                        shadow.yOffset: 3
                        shadow.color: Qt.rgba(0, 0, 0, 0.22)
                    }

                    QQC2.Label {
                        visible: root.forwardAddresses.length === 0
                        width: forwardMenu.availableWidth
                        height: visible ? implicitHeight : 0
                        leftPadding: 12
                        rightPadding: 28
                        topPadding: 10
                        bottomPadding: 10
                        text: qsTr("This account has no verified forwarding addresses yet. Add one in Gmail, then come back.")
                        wrapMode: Text.Wrap
                        lineHeight: 1.17
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: 12
                    }

                    Repeater {
                        model: root.forwardAddresses
                        delegate: QQC2.MenuItem {
                            id: address
                            required property var modelData
                            text: modelData.name ? modelData.name + " <" + modelData.email + ">" : modelData.email
                            leftPadding: 12
                            rightPadding: 12
                            contentItem: RowLayout {
                                spacing: 8
                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: address.text
                                    textFormat: Text.PlainText
                                    elide: Text.ElideMiddle
                                    color: Kirigami.Theme.textColor
                                }
                                Kirigami.Icon {
                                    visible: address.modelData.email === root.forwardTo
                                    source: "checkmark-symbolic"
                                    implicitWidth: 16
                                    implicitHeight: 16
                                }
                            }
                            onTriggered: root.forwardTo = modelData.email
                            background: MenuHighlight {
                                active: address.highlighted || address.modelData.email === root.forwardTo
                            }
                        }
                    }

                    QQC2.MenuSeparator {}

                    QQC2.MenuItem {
                        id: addForward
                        text: qsTr("Add a forwarding address in Gmail…")
                        leftPadding: 12
                        rightPadding: 12
                        background: MenuHighlight { active: addForward.highlighted }
                        contentItem: RowLayout {
                            spacing: 10
                            Kirigami.Icon {
                                source: "link"
                                implicitWidth: 16
                                implicitHeight: 16
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                text: addForward.text
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Kirigami.Theme.textColor
                            }
                        }
                        onTriggered: Qt.openUrlExternally("https://mail.google.com/mail/?authuser="
                            + encodeURIComponent(root.accountEmail) + "#settings/fwdandpop")
                    }
                }
            }
        }
    }
}
