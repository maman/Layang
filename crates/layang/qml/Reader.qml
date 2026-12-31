// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC
import QtQuick.Layouts
import QtWebEngine
import org.kde.kirigami as Kirigami

Item {
    id: reader
    required property var folders
    required property color secondary
    property var row: null
    property var messages: []
    property var bodyAttachments: ({})
    property var invitation: null
    property bool offline: false
    property string subject: ""
    property string messageId: ""
    property string requestedUrl: ""
    property string loadedUrl: ""
    property bool failed: false
    property bool imagesBlocked: false

    // Conversation metadata from the thread event.
    property bool gone: false
    property bool spam: false
    property bool failedSenderChecks: false
    property string senderDomain: ""
    property bool mailingList: false
    property Component replyEditor: null
    property bool showReplyBar: true

    // Internal state used by the shared body view.
    property string browsedUrl: ""
    property string loadedPageUrl: ""
    property Item bodySlot: null
    property bool detailsExpanded: false
    property real bodyHeight: 220
    property bool measuringBody: false
    property int measureAttempts: 0
    property int remeasureAttempts: 0
    property real headerExtent: 140

    signal action(string name, var data)

    readonly property double thread: row?.thread ?? -1
    readonly property bool narrow: width < 600
    readonly property int inset: narrow ? 14 : 22
    readonly property int topInset: narrow ? 14 : 16
    readonly property int bodyLeft: narrow ? 14 : 62
    readonly property bool hasConversation: !!row && !gone
    readonly property bool bodyReady: requestedUrl !== "" && loadedUrl === requestedUrl
    readonly property bool pageShown: bodyReady && loadedPageUrl !== "" && loadedPageUrl === browsedUrl

    readonly property color viewColor: paletteProbe.palette.base
    readonly property color altColor: paletteProbe.palette.alternateBase
    readonly property color windowColor: paletteProbe.palette.window
    readonly property color buttonColor: paletteProbe.palette.button
    readonly property color textColor: paletteProbe.palette.text
    readonly property color dimColor: paletteProbe.palette.placeholderText
    readonly property color highlightColor: Kirigami.Theme.highlightColor
    readonly property color negativeColor: Kirigami.Theme.negativeTextColor
    readonly property color neutralColor: Kirigami.Theme.neutralTextColor
    readonly property color separator: Qt.alpha(textColor, dark ? 0.13 : 0.16)
    readonly property color buttonBorder: Qt.alpha(textColor, dark ? 0.22 : 0.28)
    readonly property bool dark: paletteProbe.palette.base.hslLightness < 0.5

    function latestMessage() {
        return messages.length ? messages[messages.length - 1] : null
    }

    function latestId() {
        const message = latestMessage()
        return message ? message.id : ""
    }

    function formatDate(ms) {
        const date = new Date(Number(ms) || 0)
        const today = new Date()
        if (date.toDateString() === today.toDateString())
            return qsTr("Today %1").arg(Qt.formatTime(date, "HH:mm"))
        today.setHours(0, 0, 0, 0)
        const weekStart = new Date(today)
        weekStart.setDate(today.getDate() - 6)
        if (date >= weekStart && date < today)
            return Qt.formatDateTime(date, "ddd HH:mm")
        return Qt.formatDateTime(date, "d MMM HH:mm")
    }

    function formatSize(bytes) {
        const value = Number(bytes) || 0
        if (value >= 1048576)
            return (value / 1048576).toFixed(1) + " MB"
        if (value >= 1024)
            return Math.round(value / 1024) + " KB"
        return value + " B"
    }

    function attachmentType(attachment) {
        const name = String(attachment?.name ?? "")
        const dot = name.lastIndexOf(".")
        let ext = dot >= 0 ? name.slice(dot + 1).toUpperCase() : ""
        if (!ext) {
            const mime = String(attachment?.mime ?? "").toLowerCase()
            if (mime === "application/pdf")
                ext = "PDF"
            else if (mime.startsWith("image/"))
                ext = mime.slice(6, 10).toUpperCase()
            else if (mime.includes("word"))
                ext = "DOC"
            else if (mime.includes("sheet") || mime.includes("excel"))
                ext = "XLS"
            else
                ext = "FILE"
        }
        return ext.slice(0, 4)
    }

    function attachmentColor(attachment) {
        const kind = attachmentType(attachment).toLowerCase()
        if (kind === "pdf")
            return "#da4453"
        if (["png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "bmp"].includes(kind))
            return "#27ae60"
        if (["doc", "docx", "odt", "txt", "rtf"].includes(kind))
            return "#3daee9"
        if (["xls", "xlsx", "ods", "csv"].includes(kind))
            return "#27ae60"
        if (["zip", "gz", "tar", "7z", "rar"].includes(kind))
            return "#f67400"
        return highlightColor
    }

    function recipientLine(message) {
        const toValue = message?.to ?? ""
        const to = Array.isArray(toValue) ? toValue.join(", ") : String(toValue)
        let line = to ? qsTr("to %1").arg(to) : qsTr("to me")
        const ccValue = message?.cc ?? ""
        if (ccValue) {
            const cc = Array.isArray(ccValue) ? ccValue.join(", ") : String(ccValue)
            line += " \u00b7 " + qsTr("Cc %1").arg(cc)
        }
        return line
    }

    function isListMessage(message) {
        return !!(reader.mailingList || message?.mailingList)
    }

    function senderLabel(message) {
        const name = message?.from ?? ""
        return message?.isMe ? name + " " + qsTr("(me)") : name
    }

    function metaSummary() {
        if (reader.spam || reader.failedSenderChecks) {
            const n = reader.row?.count ?? reader.messages.length
            return n === 1 ? qsTr("1 message") : qsTr("%1 messages").arg(n)
        }
        const message = latestMessage()
        if (isListMessage(message)) {
            const parts = []
            if (message?.from)
                parts.push(message.from)
            if (message?.email)
                parts.push(message.email)
            parts.push(qsTr("Mailing list"))
            return parts.join(" \u00b7 ")
        }
        const n = reader.row?.count ?? reader.messages.length
        const countText = n === 1 ? qsTr("1 message") : qsTr("%1 messages").arg(n)
        const who = reader.row?.participants ?? ""
        return who ? countText + " \u00b7 " + who : countText
    }

    function escapeHtml(value) {
        return String(value ?? "")
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
    }

    function spamBannerText() {
        const domain = escapeHtml(reader.senderDomain)
        if (reader.spam && reader.failedSenderChecks) {
            return qsTr("<b>Gmail marked this as spam.</b> It says it is from <b>%1</b>, but it failed Gmail's sender checks, so it may not be from them. Links and images are turned off.").arg(domain)
        }
        if (reader.spam)
            return qsTr("<b>Gmail marked this as spam.</b> Links and images are turned off.")
        return qsTr("<b>This sender failed Gmail's checks.</b> It says it is from <b>%1</b>, so it may not be from them. Links and images are turned off.").arg(domain)
    }

    function themeUrl(url) {
        return url + (url.includes("?") ? "&" : "?") + "theme=" + (reader.dark ? "dark" : "light")
            + (reader.spam || reader.failedSenderChecks ? "&restricted=1" : "")
    }

    function switchMessage(id) {
        invitation = null
        imagesBlocked = false
        loadedUrl = ""
        requestedUrl = ""
        browsedUrl = ""
        loadedPageUrl = ""
        bodyHeight = 220
        measuringBody = false
        measureAttempts = 0
        retryMeasure.stop()
        remeasureTimer.stop()
        browser.stop()
        failed = false
        detailsExpanded = false
        messageId = id
        senderDomain = messages.find(m => m.id === id)?.failedSenderDomain ?? ""
        failedSenderChecks = !!senderDomain
        if (id)
            Mailbox.read(id)
    }

    function select(item) {
        switchMessage("")
        messages = []
        bodyAttachments = ({})
        row = item
        subject = row?.subject ?? ""
        gone = false
        spam = false
        failedSenderChecks = false
        senderDomain = ""
        mailingList = false
        detailsExpanded = false
        if (row)
            Mailbox.open(thread)
    }

    function showThread(event) {
        if (event.thread !== thread)
            return
        subject = event.subject ?? ""
        messages = event.messages ?? []
        bodyAttachments = ({})
        gone = !!event.gone
        spam = !!event.spam
        mailingList = !!event.mailingList
        detailsExpanded = false
        if (gone) {
            switchMessage("")
        } else if (messages.length) {
            switchMessage(messages[messages.length - 1].id)
            scroll.contentY = 0
        } else {
            failed = true
        }
    }

    function showBody(event) {
        if (!messageId || event.id !== messageId || requestedUrl)
            return
        if (event.type === "bodyError" || !/^mail:\/\/body\/[0-9]+$/.test(event.url)) {
            failed = true
            return
        }
        failed = false
        imagesBlocked = !!event.imagesBlocked
        invitation = event.invitation ?? null
        if (event.attachments && typeof event.attachments.length === "number") {
            const attachments = []
            for (let i = 0; i < event.attachments.length; ++i)
                attachments.push(event.attachments[i])
            reader.bodyAttachments = Object.assign({}, reader.bodyAttachments, { [event.id]: attachments })
        }
        requestedUrl = event.url
        loadedUrl = ""
        loadedPageUrl = ""
        bodyHeight = 220
        measuringBody = false
        measureAttempts = 0
        retryMeasure.stop()
        remeasureTimer.stop()
        browsedUrl = themeUrl(requestedUrl)
        if (browser.url.toString() !== browsedUrl)
            browser.url = browsedUrl
        Qt.callLater(reader.syncBrowserGeometry)
    }

    function syncBrowserGeometry() {
        const slot = reader.bodySlot
        if (!slot || !reader.hasConversation) {
            return
        }
        const position = slot.mapToItem(contentRoot, 0, 0)
        reader.headerExtent = position.y
        browser.x = position.x
        browser.y = position.y
        browser.width = slot.width
        browser.height = reader.pageShown && !reader.measuringBody ? reader.bodyHeight : 1
    }

    function applyLoadedBody(url, pageUrl) {
        if (!reader.requestedUrl || reader.requestedUrl !== url || reader.browsedUrl !== pageUrl)
            return
        if (reader.loadedUrl === url && reader.loadedPageUrl === pageUrl)
            return
        const size = browser.contentsSize
        const measured = Math.ceil(size.height)
        const widthSettled = Math.abs(size.width - browser.width) <= 1.5
        if ((measured <= 1 || !widthSettled) && reader.measureAttempts < 40) {
            reader.measureAttempts += 1
            retryMeasure.restart()
            return
        }
        reader.measureAttempts = 0
        reader.bodyHeight = Math.max(1, measured)
        reader.loadedUrl = url
        reader.loadedPageUrl = pageUrl
        reader.measuringBody = false
        reader.syncBrowserGeometry()
    }

    function remeasureBody() {
        if (!reader.pageShown || !reader.bodySlot)
            return
        reader.measuringBody = true
        reader.remeasureAttempts = 0
        browser.height = 1
        remeasureTimer.restart()
    }

    function finishRemeasure() {
        if (!reader.pageShown || !reader.bodySlot) {
            reader.measuringBody = false
            return
        }
        const size = browser.contentsSize
        const widthSettled = Math.abs(size.width - browser.width) <= 1.5
        if (!widthSettled && reader.remeasureAttempts < 10) {
            reader.remeasureAttempts += 1
            remeasureTimer.restart()
            return
        }
        const measured = Math.ceil(size.height)
        if (measured > 1)
            reader.bodyHeight = measured
        reader.measuringBody = false
        reader.syncBrowserGeometry()
    }

    Timer {
        id: retryMeasure
        interval: 40
        repeat: false
        onTriggered: reader.applyLoadedBody(reader.requestedUrl, reader.browsedUrl)
    }

    Timer {
        id: remeasureTimer
        interval: 40
        repeat: false
        onTriggered: reader.finishRemeasure()
    }

    onBodySlotChanged: Qt.callLater(reader.syncBrowserGeometry)
    onBodyReadyChanged: Qt.callLater(reader.syncBrowserGeometry)
    onWidthChanged: Qt.callLater(reader.syncBrowserGeometry)
    onHeightChanged: Qt.callLater(reader.syncBrowserGeometry)
    onDarkChanged: {
        if (reader.requestedUrl) {
            reader.loadedUrl = ""
            reader.loadedPageUrl = ""
            reader.bodyHeight = 220
            reader.measuringBody = false
            reader.measureAttempts = 0
            retryMeasure.stop()
            remeasureTimer.stop()
            reader.browsedUrl = reader.themeUrl(reader.requestedUrl)
            browser.stop()
            browser.url = reader.browsedUrl
        }
    }
    onReplyEditorChanged: {
        if (replyEditor !== null) {
            scroll.contentY = 0
            Qt.callLater(reader.syncBrowserGeometry)
        }
    }

    component FlatIconButton: QQC.ToolButton {
        id: control
        property string accessibleName: ""
        flat: true
        display: QQC.AbstractButton.IconOnly
        implicitWidth: 30
        implicitHeight: 30
        icon.width: 16
        icon.height: 16
        Accessible.name: accessibleName
    }

    component MetaChip: Rectangle {
        id: chip
        property string label
        property color textColor
        property color fillColor
        property color strokeColor
        implicitHeight: 21
        implicitWidth: labelLabel.implicitWidth + 14
        radius: 4
        color: fillColor
        border.width: 1
        border.color: strokeColor
        QQC.Label {
            id: labelLabel
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: chip.label
            color: chip.textColor
            font.pixelSize: 12
        }
    }

    QQC.Control {
        id: paletteProbe
        visible: false
        width: 0
        height: 0
    }

    Rectangle {
        anchors.fill: parent
        color: reader.viewColor
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: Math.min(parent.width - 24, 480)
        visible: !reader.row
        icon.name: "mail-message-symbolic"
        text: qsTr("No conversation selected")
        explanation: qsTr("Select a conversation in the list to read it here.")
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: Math.min(parent.width - 24, 480)
        visible: !!reader.row && reader.gone
        icon.name: "mail-message-symbolic"
        text: qsTr("This conversation was moved or deleted")
        explanation: qsTr("It changed on another device or in Gmail on the web.")
        helpfulAction: Kirigami.Action {
            icon.name: "search"
            text: qsTr("Find in All Mail")
            onTriggered: reader.action("findInAllMail", {thread: reader.thread})
        }
    }

    Flickable {
        id: scroll
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: footerArea.top
        visible: reader.hasConversation
        clip: true
        contentWidth: width
        contentHeight: contentRoot.height
        boundsBehavior: Flickable.StopAtBounds
        onContentHeightChanged: Qt.callLater(reader.syncBrowserGeometry)
        onWidthChanged: Qt.callLater(reader.syncBrowserGeometry)
        onHeightChanged: Qt.callLater(reader.syncBrowserGeometry)
        QQC.ScrollBar.vertical: QQC.ScrollBar {}

        Item {
            id: contentRoot
            width: scroll.width
            height: reader.topInset + contentColumn.implicitHeight + 16

            ColumnLayout {
                id: contentColumn
                x: reader.inset
                y: reader.topInset
                width: contentRoot.width - 2 * reader.inset
                spacing: 0
                onImplicitHeightChanged: Qt.callLater(reader.syncBrowserGeometry)
                onWidthChanged: Qt.callLater(reader.syncBrowserGeometry)

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 6
                    textFormat: Text.PlainText
                    text: reader.subject || qsTr("(No subject)")
                    color: reader.textColor
                    font.pixelSize: 20
                    font.bold: true
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                }

                Flow {
                    id: metaFlow
                    Layout.fillWidth: true
                    Layout.bottomMargin: 12
                    spacing: 6

                    LabelChips {
                        id: metaLabelChips
                        visible: metaLabels.length > 0
                        width: Math.min(implicitWidth, metaFlow.width)
                        labels: metaLabels
                        readonly property var metaLabels: reader.row
                            ? reader.folders.filter(f => !f.icon && (reader.row.labels ?? []).includes(f.name))
                            : []
                    }
                    MetaChip {
                        visible: !!reader.row?.inbox && !reader.mailingList && !reader.spam && !reader.failedSenderChecks
                        label: qsTr("Inbox")
                        textColor: reader.textColor
                        fillColor: reader.buttonColor
                        strokeColor: reader.buttonBorder
                    }
                    MetaChip {
                        visible: reader.spam || reader.failedSenderChecks
                        label: qsTr("Spam")
                        textColor: reader.negativeColor
                        fillColor: reader.buttonColor
                        strokeColor: reader.negativeColor
                    }
                    QQC.Label {
                        textFormat: Text.PlainText
                        text: reader.metaSummary()
                        color: reader.dimColor
                        font.pixelSize: 12
                        width: Math.min(implicitWidth, metaFlow.width)
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                    }
                }

                Kirigami.InlineMessage {
                    id: spamBanner
                    visible: reader.spam || reader.failedSenderChecks
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    Layout.rightMargin: 8
                    Layout.topMargin: 8
                    Layout.bottomMargin: 20
                    type: Kirigami.MessageType.Error
                    icon.name: "mail-mark-junk"
                    icon.color: reader.negativeColor
                    text: reader.spamBannerText()
                    rightPadding: notSpam.implicitWidth + Kirigami.Units.largeSpacing
                    QQC.Button {
                        id: notSpam
                        anchors.right: parent.right
                        anchors.rightMargin: Kirigami.Units.smallSpacing
                        anchors.verticalCenter: parent.verticalCenter
                        text: qsTr("Not Spam")
                        onClicked: reader.action("notSpam", {thread: reader.thread})
                    }
                }

                Rectangle {
                    id: messagesCard
                    visible: reader.messages.length > 0
                    Layout.fillWidth: true
                    implicitHeight: messagesColumn.implicitHeight + 2
                    color: "transparent"
                    border.width: 1
                    border.color: reader.separator
                    radius: 6

                    ColumnLayout {
                        id: messagesColumn
                        x: 1
                        y: 1
                        width: parent.width - 2
                        spacing: 0

                        Repeater {
                            model: reader.messages

                            delegate: ColumnLayout {
                                id: entry
                                required property int index
                                required property var modelData
                                readonly property bool expanded: !!modelData && modelData.id === reader.messageId
                                readonly property var attachments: reader.bodyAttachments[modelData?.id] ?? modelData?.attachments ?? []
                                Layout.fillWidth: true
                                spacing: 0

                                onExpandedChanged: {
                                    if (expanded) {
                                        reader.bodySlot = bodySlot
                                        Qt.callLater(reader.syncBrowserGeometry)
                                    } else if (reader.bodySlot === bodySlot) {
                                        reader.bodySlot = null
                                    }
                                }
                                Component.onCompleted: {
                                    if (expanded) {
                                        reader.bodySlot = bodySlot
                                        Qt.callLater(reader.syncBrowserGeometry)
                                    }
                                }
                                Component.onDestruction: {
                                    if (reader.bodySlot === bodySlot)
                                        reader.bodySlot = null
                                }

                                QQC.AbstractButton {
                                    id: collapsed
                                    visible: !entry.expanded
                                    Layout.fillWidth: true
                                    implicitHeight: 44
                                    leftPadding: 12
                                    rightPadding: 12
                                    topPadding: 9
                                    bottomPadding: 9
                                    hoverEnabled: true
                                    activeFocusOnTab: true
                                    Accessible.name: qsTr("Expand message from %1").arg(entry.modelData.from ?? "")
                                    onClicked: reader.switchMessage(entry.modelData.id)
                                    background: Rectangle {
                                        color: collapsed.hovered || collapsed.visualFocus
                                            ? Qt.tint(reader.altColor, Qt.alpha(reader.highlightColor, 0.10))
                                            : reader.altColor
                                        topLeftRadius: entry.index === 0 ? 5 : 0
                                        topRightRadius: entry.index === 0 ? 5 : 0
                                        border.width: collapsed.visualFocus ? 1 : 0
                                        border.color: reader.highlightColor
                                    }
                                    contentItem: RowLayout {
                                        spacing: 10
                                        Avatar {
                                            size: 26
                                            photoUrl: entry.modelData.photoUrl ?? ""
                                            name: entry.modelData.from ?? ""
                                        }
                                        QQC.Label {
                                            Layout.preferredWidth: reader.narrow ? -1 : 150
                                            Layout.fillWidth: reader.narrow
                                            textFormat: Text.PlainText
                                            text: reader.senderLabel(entry.modelData)
                                            color: reader.textColor
                                            elide: Text.ElideRight
                                            maximumLineCount: 1
                                            font.pixelSize: 13
                                        }
                                        QQC.Label {
                                            visible: !reader.narrow
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            textFormat: Text.PlainText
                                            text: entry.modelData.snippet ?? ""
                                            maximumLineCount: 1
                                            elide: Text.ElideRight
                                            color: reader.dimColor
                                            font.pixelSize: 13
                                        }
                                        QQC.Label {
                                            textFormat: Text.PlainText
                                            text: reader.formatDate(entry.modelData.time)
                                            color: reader.dimColor
                                            font.pixelSize: 12
                                        }
                                    }
                                }

                                ColumnLayout {
                                    visible: entry.expanded
                                    Layout.fillWidth: true
                                    spacing: 0

                                    RowLayout {
                                        Layout.fillWidth: true
                                        Layout.leftMargin: 14
                                        Layout.rightMargin: 14
                                        Layout.topMargin: 12
                                        spacing: 10

                                        Avatar {
                                            Layout.alignment: Qt.AlignTop
                                            size: 38
                                            photoUrl: entry.modelData.photoUrl ?? ""
                                            name: entry.modelData.from ?? ""
                                        }

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            spacing: 1

                                            RowLayout {
                                                visible: !reader.narrow
                                                Layout.fillWidth: true
                                                spacing: 6
                                                QQC.Label {
                                                    textFormat: Text.PlainText
                                                    text: reader.senderLabel(entry.modelData)
                                                    color: reader.textColor
                                                    font.bold: true
                                                    font.pixelSize: 13
                                                    elide: Text.ElideRight
                                                    maximumLineCount: 1
                                                }
                                                QQC.Label {
                                                    visible: !!entry.modelData.email
                                                    Layout.fillWidth: true
                                                    Layout.minimumWidth: 0
                                                    textFormat: Text.PlainText
                                                    text: entry.modelData.email ?? ""
                                                    color: reader.dimColor
                                                    font.pixelSize: 12
                                                    elide: Text.ElideRight
                                                    maximumLineCount: 1
                                                }
                                            }
                                            QQC.Label {
                                                visible: reader.narrow
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                textFormat: Text.PlainText
                                                text: reader.senderLabel(entry.modelData)
                                                color: reader.textColor
                                                font.bold: true
                                                font.pixelSize: 13
                                                wrapMode: Text.Wrap
                                            }
                                            QQC.Label {
                                                visible: reader.narrow && !!entry.modelData.email
                                                Layout.fillWidth: true
                                                textFormat: Text.PlainText
                                                text: entry.modelData.email ?? ""
                                                color: reader.dimColor
                                                font.pixelSize: 12
                                                elide: Text.ElideRight
                                                maximumLineCount: 1
                                            }

                                            QQC.AbstractButton {
                                                id: toButton
                                                implicitHeight: 18
                                                padding: 0
                                                hoverEnabled: true
                                                activeFocusOnTab: true
                                                Accessible.name: reader.recipientLine(entry.modelData)
                                                onClicked: reader.detailsExpanded = !reader.detailsExpanded
                                                background: Item {}
                                                contentItem: RowLayout {
                                                    spacing: 3
                                                    QQC.Label {
                                                        Layout.fillWidth: true
                                                        Layout.minimumWidth: 0
                                                        textFormat: Text.PlainText
                                                        text: reader.recipientLine(entry.modelData)
                                                        color: reader.dimColor
                                                        font.pixelSize: 12
                                                        elide: Text.ElideRight
                                                        maximumLineCount: 1
                                                    }
                                                    Kirigami.Icon {
                                                        Layout.preferredWidth: 16
                                                        Layout.preferredHeight: 16
                                                        implicitWidth: 16
                                                        implicitHeight: 16
                                                        source: "go-down"
                                                        color: reader.dimColor
                                                        rotation: reader.detailsExpanded ? 180 : 0
                                                    }
                                                }
                                            }

                                            QQC.Label {
                                                visible: reader.detailsExpanded
                                                Layout.fillWidth: true
                                                textFormat: Text.PlainText
                                                text: qsTr("From: %1 <%2>").arg(entry.modelData.from ?? "").arg(entry.modelData.email ?? "")
                                                color: reader.dimColor
                                                font.pixelSize: 12
                                                wrapMode: Text.Wrap
                                            }
                                            QQC.Label {
                                                visible: reader.detailsExpanded && !!entry.modelData.cc
                                                Layout.fillWidth: true
                                                textFormat: Text.PlainText
                                                text: qsTr("Cc: %1").arg(Array.isArray(entry.modelData.cc) ? entry.modelData.cc.join(", ") : (entry.modelData.cc ?? ""))
                                                color: reader.dimColor
                                                font.pixelSize: 12
                                                wrapMode: Text.Wrap
                                            }
                                            QQC.Label {
                                                visible: reader.detailsExpanded
                                                Layout.fillWidth: true
                                                textFormat: Text.PlainText
                                                text: Qt.formatDateTime(new Date(Number(entry.modelData.time) || 0), "dddd d MMMM yyyy HH:mm")
                                                color: reader.dimColor
                                                font.pixelSize: 12
                                                wrapMode: Text.Wrap
                                            }
                                        }

                                        QQC.Label {
                                            Layout.alignment: Qt.AlignTop
                                            Layout.topMargin: 3
                                            textFormat: Text.PlainText
                                            text: reader.formatDate(entry.modelData.time)
                                            color: reader.dimColor
                                            font.pixelSize: 12
                                            wrapMode: Text.NoWrap
                                        }

                                        FlatIconButton {
                                            icon.name: entry.modelData.starred ? "starred-symbolic" : "non-starred-symbolic"
                                            icon.color: entry.modelData.starred ? reader.neutralColor : reader.textColor
                                            accessibleName: entry.modelData.starred ? qsTr("Unstar") : qsTr("Star")
                                            onClicked: reader.action("star", {
                                                thread: reader.thread,
                                                id: entry.modelData.id,
                                                starred: !entry.modelData.starred
                                            })
                                        }
                                        FlatIconButton {
                                            icon.name: "mail-reply-sender"
                                            icon.color: reader.textColor
                                            accessibleName: qsTr("Reply")
                                            onClicked: reader.action("reply", {
                                                thread: reader.thread,
                                                id: entry.modelData.id
                                            })
                                        }
                                    }

                                    Kirigami.InlineMessage {
                                        id: imagesBanner
                                        visible: entry.expanded && reader.imagesBlocked
                                            && reader.bodyReady && !reader.spam && !reader.failedSenderChecks
                                        Layout.fillWidth: true
                                        Layout.leftMargin: reader.bodyLeft + 8
                                        Layout.rightMargin: 14 + 8
                                        Layout.topMargin: 18
                                        type: Kirigami.MessageType.Information
                                        icon.name: "photo-symbolic"
                                        icon.color: reader.highlightColor
                                        text: qsTr("Remote images in this message are blocked.")
                                        rightPadding: imageActions.implicitWidth + Kirigami.Units.largeSpacing
                                        Row {
                                            id: imageActions
                                            anchors.right: parent.right
                                            anchors.rightMargin: Kirigami.Units.smallSpacing
                                            anchors.verticalCenter: parent.verticalCenter
                                            spacing: Kirigami.Units.smallSpacing
                                            QQC.Button {
                                                text: qsTr("Show Images")
                                                onClicked: reader.action("showImages", {
                                                    thread: reader.thread,
                                                    id: entry.modelData.id,
                                                    always: false
                                                })
                                            }
                                            QQC.Button {
                                                visible: !reader.narrow && reader.isListMessage(entry.modelData)
                                                text: qsTr("Always Show from This Sender")
                                                onClicked: reader.action("showImages", {
                                                    thread: reader.thread,
                                                    id: entry.modelData.id,
                                                    always: true
                                                })
                                            }
                                        }
                                    }

                                    Loader {
                                        Layout.fillWidth: true
                                        Layout.leftMargin: reader.bodyLeft
                                        Layout.rightMargin: 14
                                        Layout.topMargin: 12
                                        active: entry.expanded && !!reader.invitation
                                        visible: active
                                        sourceComponent: InvitationCard {
                                            event: reader.invitation ?? ({})
                                            offline: reader.offline
                                            onRespond: answer => reader.action("rsvp", {answer})
                                        }
                                    }
                                    Item {
                                        id: bodyWrap
                                        Layout.fillWidth: true
                                        Layout.leftMargin: reader.bodyLeft
                                        Layout.rightMargin: 14
                                        Layout.topMargin: 10
                                        implicitHeight: bodySlot.height

                                        Item {
                                            id: bodySlot
                                            width: Math.min(640, parent.width)
                                            height: reader.pageShown ? reader.bodyHeight : 220

                                            QQC.Label {
                                                anchors.centerIn: parent
                                                visible: reader.failed
                                                textFormat: Text.PlainText
                                                text: qsTr("Could not load this message")
                                                color: reader.dimColor
                                            }
                                        }
                                    }

                                    Item {
                                        id: attachmentsWrap
                                        visible: entry.expanded && reader.bodyReady && entry.attachments.length > 0
                                        Layout.fillWidth: true
                                        Layout.leftMargin: reader.bodyLeft
                                        Layout.rightMargin: 14
                                        Layout.topMargin: 12
                                        implicitHeight: attachmentsFlow.implicitHeight

                                        Flow {
                                            id: attachmentsFlow
                                            width: parent.width
                                            spacing: 8

                                            Repeater {
                                                model: entry.attachments

                                                delegate: QQC.AbstractButton {
                                                    id: attachmentTile
                                                    required property var modelData
                                                    width: reader.narrow ? attachmentsFlow.width : 220
                                                    implicitHeight: 54
                                                    height: 54
                                                    leftPadding: 10
                                                    rightPadding: 10
                                                    topPadding: 8
                                                    bottomPadding: 8
                                                    hoverEnabled: true
                                                    activeFocusOnTab: true
                                                    Accessible.name: qsTr("Attachment %1, %2").arg(modelData.name ?? "").arg(reader.formatSize(modelData.size ?? 0))
                                                    onClicked: reader.action("downloadAttachment", {
                                                        thread: reader.thread,
                                                        id: entry.modelData.id,
                                                        partId: modelData.id ?? "",
                                                        name: modelData.name ?? "",
                                                        mime: modelData.mime ?? "",
                                                        size: modelData.size ?? 0
                                                    })
                                                    background: Rectangle {
                                                        radius: 6
                                                        color: attachmentTile.hovered || attachmentTile.visualFocus
                                                            ? Qt.tint(reader.altColor, Qt.alpha(reader.highlightColor, 0.08))
                                                            : reader.altColor
                                                        border.width: 1
                                                        border.color: attachmentTile.visualFocus ? reader.highlightColor : reader.separator
                                                    }
                                                    contentItem: RowLayout {
                                                        spacing: 10
                                                        Rectangle {
                                                            Layout.alignment: Qt.AlignVCenter
                                                            Layout.preferredWidth: 30
                                                            Layout.preferredHeight: 36
                                                            radius: 3
                                                            color: reader.attachmentColor(attachmentTile.modelData)
                                                            QQC.Label {
                                                                anchors.centerIn: parent
                                                                textFormat: Text.PlainText
                                                                text: reader.attachmentType(attachmentTile.modelData)
                                                                color: "white"
                                                                font.pixelSize: 9
                                                                font.bold: true
                                                            }
                                                        }
                                                        ColumnLayout {
                                                            Layout.fillWidth: true
                                                            Layout.minimumWidth: 0
                                                            Layout.alignment: Qt.AlignVCenter
                                                            spacing: 0
                                                            QQC.Label {
                                                                Layout.fillWidth: true
                                                                textFormat: Text.PlainText
                                                                text: attachmentTile.modelData.name ?? ""
                                                                color: reader.textColor
                                                                elide: Text.ElideRight
                                                                maximumLineCount: 1
                                                                font.pixelSize: 13
                                                            }
                                                            QQC.Label {
                                                                textFormat: Text.PlainText
                                                                text: reader.formatSize(attachmentTile.modelData.size ?? 0)
                                                                color: reader.dimColor
                                                                font.pixelSize: 12
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    Item {
                                        Layout.fillWidth: true
                                        visible: entry.expanded
                                        implicitHeight: 14
                                    }
                                }

                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 1
                                    visible: entry.index < reader.messages.length - 1
                                    color: reader.separator
                                }
                            }
                        }
                    }
                }

                Item {
                    visible: reader.failed && reader.messages.length === 0
                    Layout.fillWidth: true
                    implicitHeight: 220
                    QQC.Label {
                        anchors.centerIn: parent
                        textFormat: Text.PlainText
                        text: qsTr("Could not load this message")
                        color: reader.dimColor
                    }
                }
            }

            WebEngineView {
                id: browser
                z: 1
                profile: Shell.mailProfile
                backgroundColor: "transparent"
                settings.javascriptEnabled: false
                settings.javascriptCanOpenWindows: false
                settings.focusOnNavigationEnabled: false
                visible: reader.hasConversation && (reader.pageShown || reader.requestedUrl !== "")
                opacity: reader.pageShown ? 1 : 0
                onContentsSizeChanged: {
                    if (reader.pageShown && !reader.measuringBody
                            && Math.abs(contentsSize.width - browser.width) <= 1.5) {
                        const measured = Math.ceil(contentsSize.height)
                        if (measured > reader.bodyHeight) {
                            reader.bodyHeight = measured
                            reader.syncBrowserGeometry()
                        }
                    }
                }
                onContextMenuRequested: request => request.accepted = true
                onNewWindowRequested: request => { /* Never open a new view. */ }
                onNavigationRequested: request => {
                    request.action = request.url.toString() === reader.browsedUrl
                        ? WebEngineView.AcceptRequest : WebEngineView.IgnoreRequest
                }
                onLoadingChanged: info => {
                    if (!reader.browsedUrl || info.url.toString() !== reader.browsedUrl)
                        return
                    if (info.status === WebEngineView.LoadSucceededStatus) {
                        const url = reader.requestedUrl
                        const pageUrl = reader.browsedUrl
                        Qt.callLater(function() { reader.applyLoadedBody(url, pageUrl) })
                    } else if (info.status === WebEngineView.LoadFailedStatus) {
                        retryMeasure.stop()
                        reader.loadedUrl = ""
                        reader.loadedPageUrl = ""
                        reader.failed = true
                        reader.syncBrowserGeometry()
                    } else if (info.status === WebEngineView.LoadStoppedStatus) {
                        retryMeasure.stop()
                        reader.loadedUrl = ""
                        reader.loadedPageUrl = ""
                        reader.syncBrowserGeometry()
                    }
                }
            }

            // Let the pane scroll when the pointer is over the mail body. The
            // overlay handles wheel events only; clicks and selection reach WebEngineView.
            Item {
                id: bodyWheelOverlay
                z: 2
                visible: reader.pageShown
                x: browser.x
                y: browser.y
                width: browser.width
                height: browser.height
                WheelHandler {
                    blocking: true
                    onWheel: function(event) {
                        if (!scroll.visible)
                            return
                        const delta = event.pixelDelta.y !== 0 ? event.pixelDelta.y : event.angleDelta.y / 120 * 60
                        if (delta === 0)
                            return
                        const maximum = Math.max(0, scroll.contentHeight - scroll.height)
                        scroll.contentY = Math.max(0, Math.min(maximum, scroll.contentY - delta))
                        event.accepted = true
                    }
                }
            }
        }
    }

    Connections {
        target: reader.bodySlot
        function onXChanged() { Qt.callLater(reader.syncBrowserGeometry) }
        function onYChanged() { Qt.callLater(reader.syncBrowserGeometry) }
        function onWidthChanged() { reader.remeasureBody() }
        function onHeightChanged() { Qt.callLater(reader.syncBrowserGeometry) }
    }

    Item {
        id: footerArea
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        visible: reader.hasConversation && reader.messages.length > 0 && (reader.showReplyBar || reader.replyEditor !== null)
        height: {
            if (!visible)
                return 0
            if (reader.replyEditor !== null)
                return Math.max(120, reader.height - reader.headerExtent)
            return 46
        }

        Rectangle {
            id: replyBar
            visible: reader.replyEditor === null
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 46
            color: reader.windowColor

            Rectangle {
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: reader.separator
            }

            RowLayout {
                id: replyRow
                anchors.fill: parent
                anchors.leftMargin: reader.narrow ? 10 : 22
                anchors.rightMargin: reader.narrow ? 10 : 22
                spacing: 6

                QQC.Button {
                    id: replyButton
                    text: qsTr("Reply")
                    icon.name: "mail-reply-sender"
                    icon.width: 16
                    icon.height: 16
                    Layout.alignment: Qt.AlignVCenter
                    Layout.fillWidth: reader.narrow
                    Layout.preferredWidth: reader.narrow ? 1 : implicitWidth
                    onClicked: reader.action("reply", {
                        thread: reader.thread,
                        id: reader.latestId()
                    })
                }
                QQC.Button {
                    text: qsTr("Reply All")
                    icon.name: "mail-reply-all"
                    icon.width: 16
                    icon.height: 16
                    Layout.alignment: Qt.AlignVCenter
                    Layout.fillWidth: reader.narrow
                    Layout.preferredWidth: reader.narrow ? 1 : implicitWidth
                    onClicked: reader.action("replyAll", {
                        thread: reader.thread,
                        id: reader.latestId()
                    })
                }
                QQC.Button {
                    text: qsTr("Forward")
                    icon.name: "mail-forward"
                    icon.width: 16
                    icon.height: 16
                    Layout.alignment: Qt.AlignVCenter
                    Layout.fillWidth: reader.narrow
                    Layout.preferredWidth: reader.narrow ? 1 : implicitWidth
                    onClicked: reader.action("forward", {
                        thread: reader.thread,
                        id: reader.latestId()
                    })
                }
                Item {
                    visible: !reader.narrow
                    Layout.fillWidth: true
                }
            }
        }

        Loader {
            id: replyLoader
            anchors.fill: parent
            visible: reader.replyEditor !== null
            active: visible
            sourceComponent: reader.replyEditor
            clip: true
        }
    }
}
