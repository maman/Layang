// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC
import QtQuick.Dialogs
import QtQuick.Layouts
import Qt.labs.folderlistmodel
import org.kde.kirigami as Kirigami

Item {
    id: root

    // Incoming draft. The component keeps its own editing state and emits a
    // complete snapshot through saveDraft() and submit().
    property var draft
    property var accounts: []
    property bool inline: false

    signal submit(var draft, string mode, double when)
    signal saveDraft(var draft)
    signal discard()
    signal popOutRequested(var draft)

    property bool ready: false
    property bool loading: false
    property string draftId: ""
    property string draftMode: "new"
    property var extraFields: ({})
    property var fromChoice: null
    property var fromChoices: []
    property var toList: []
    property var ccList: []
    property var bccList: []
    property var attachments: []
    property bool offline: false
    property double savedAt: 0
    property int undoSendSeconds: 5
    property string inReplyTo: ""
    property string references: ""
    property bool showCc: false
    property bool showBcc: false
    property string paragraphStyle: "paragraph"
    property int linkStart: 0
    property int linkEnd: 0
    property string linkSelectedText: ""

    readonly property bool narrow: width < 560
    readonly property bool dark: sysPalette.base.hslLightness < 0.5
    readonly property real maxAttachmentBytes: 25 * 1024 * 1024

    SystemPalette {
        id: sysPalette
        colorGroup: SystemPalette.Active
    }

    readonly property color viewColor: sysPalette.base
    readonly property color windowColor: sysPalette.window
    readonly property color buttonColor: sysPalette.button
    readonly property color textColor: Kirigami.Theme.textColor
    readonly property color dimColor: Kirigami.Theme.disabledTextColor
    readonly property color highlightColor: Kirigami.Theme.highlightColor
    readonly property color highlightedTextColor: Kirigami.Theme.highlightedTextColor
    readonly property color negativeColor: Kirigami.Theme.negativeTextColor
    readonly property color headerColor: Qt.tint(sysPalette.window, Qt.alpha(Kirigami.Theme.textColor, 0.065))
    readonly property color sepColor: Qt.alpha(Kirigami.Theme.textColor, 0.16)
    readonly property color buttonBorderColor: Qt.alpha(Kirigami.Theme.textColor, 0.28)
    readonly property color hoverColor: Qt.alpha(Kirigami.Theme.highlightColor, dark ? 0.16 : 0.14)
    readonly property color selectionColor: Qt.alpha(Kirigami.Theme.highlightColor, dark ? 0.30 : 0.24)

    readonly property double attachmentTotalBytes: {
        let total = 0
        for (let i = 0; i < attachments.length; ++i)
            total += Number(attachments[i].size) || 0
        return total
    }
    readonly property bool oversize: attachmentTotalBytes > maxAttachmentBytes
    readonly property int offenderIndex: {
        if (!oversize || attachments.length === 0)
            return -1
        let best = 0
        for (let i = 1; i < attachments.length; ++i) {
            if ((Number(attachments[i].size) || 0) > (Number(attachments[best].size) || 0))
                best = i
        }
        return best
    }
    readonly property var fromOptions: {
        const out = []
        const source = (fromChoices && fromChoices.length) ? fromChoices : (fromChoice ? [fromChoice] : [])
        for (let i = 0; i < source.length; ++i) {
            const choice = source[i]
            if (!choice)
                continue
            const name = String(choice.name ?? "")
            const email = String(choice.email ?? "")
            out.push({
                name: name,
                email: email,
                label: name && email ? name + " <" + email + ">" : (email || name),
                raw: choice
            })
        }
        return out
    }
    readonly property int fromIndex: {
        const email = emailOf(fromChoice)
        for (let i = 0; i < fromOptions.length; ++i) {
            if (emailOf(fromOptions[i].raw) === email && email !== "" && fromOptions[i].raw.account === fromChoice.account)
                return i
        }
        return fromOptions.length ? 0 : -1
    }
    readonly property string savedText: {
        if (offline)
            return ""
        if (savedAt > 0)
            return qsTr("Draft saved at %1").arg(Qt.formatTime(new Date(savedAt), "HH:mm"))
        return qsTr("Draft not saved yet")
    }
    readonly property bool validNow: validState()

    function copyObject(obj) {
        const out = {}
        if (!obj)
            return out
        for (const key in obj)
            out[key] = obj[key]
        return out
    }

    function formatBytes(bytes) {
        const value = Number(bytes) || 0
        if (value >= 1024 * 1024)
            return (value / (1024 * 1024)).toFixed(1) + " MB"
        if (value >= 1024)
            return Math.round(value / 1024) + " KB"
        return Math.round(value) + " B"
    }

    function pad2(value) {
        return value < 10 ? "0" + value : "" + value
    }

    function isValidEmail(address) {
        return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test((address || "").trim())
    }

    function parseRecipient(input) {
        const raw = (input || "").trim()
        if (raw === "")
            return null
        const match = raw.match(/^(.*)<([^<>]*)>\s*$/)
        if (match) {
            const name = match[1].trim().replace(/^["']|["']$/g, "")
            const email = match[2].trim()
            return { name: name, email: email, valid: isValidEmail(email) }
        }
        if (isValidEmail(raw))
            return { name: "", email: raw, valid: true }
        return { name: "", email: raw, valid: false }
    }

    function normalizeList(list) {
        const result = []
        if (!list)
            return result
        for (let i = 0; i < list.length; ++i) {
            const item = list[i]
            if (typeof item === "string") {
                const parsed = parseRecipient(item)
                if (parsed)
                    result.push(parsed)
            } else if (item) {
                const email = String(item.email ?? item.address ?? "").trim()
                const name = String(item.name ?? "").trim()
                const out = copyObject(item)
                out.name = name
                out.email = email
                out.valid = isValidEmail(email)
                result.push(out)
            }
        }
        return result
    }

    function emailOf(from) {
        if (!from)
            return ""
        if (typeof from === "string") {
            const parsed = parseRecipient(from)
            return parsed ? (parsed.email || "") : ""
        }
        return String(from.email ?? from.address ?? "").trim()
    }

    function normalizeFrom(from, choices) {
        let result = null
        if (typeof from === "string") {
            result = parseRecipient(from)
        } else if (from) {
            result = copyObject(from)
            result.name = String(result.name ?? "")
            result.email = String(result.email ?? result.address ?? "")
        }
        if (!result && choices && choices.length)
            result = copyObject(choices[0])
        return result
    }

    function normalizeAttachments(list) {
        const result = []
        if (!list)
            return result
        for (let i = 0; i < list.length; ++i) {
            const item = list[i]
            if (!item)
                continue
            let out
            if (typeof item === "string") {
                out = { name: fileNameFor(item, qsTr("Attachment")), path: pathFor(item), size: 0 }
            } else {
                out = copyObject(item)
                const path = out.path || (out.url ? pathFor(out.url) : "")
                const name = out.name || fileNameFor(path || String(out.url ?? ""), qsTr("Attachment"))
                const size = Number(out.size ?? out.sizeBytes ?? 0) || 0
                out.name = name
                out.path = path
                out.size = size
            }
            result.push(out)
        }
        return result
    }

    function fileNameFor(fileUrl, fallback) {
        const value = String(fileUrl || "").split("?")[0]
        const slash = value.lastIndexOf("/")
        const part = slash >= 0 ? value.substring(slash + 1) : value
        try {
            return decodeURIComponent(part) || fallback
        } catch (e) {
            return part || fallback
        }
    }

    function pathFor(fileUrl) {
        let value = String(fileUrl || "")
        if (value.startsWith("file://")) {
            try {
                value = decodeURIComponent(value.substring(7))
            } catch (e) {
                value = value.substring(7)
            }
        }
        return value
    }

    function folderUrlFor(fileUrl) {
        const value = String(fileUrl || "")
        const slash = value.lastIndexOf("/")
        return slash >= 0 ? value.substring(0, slash) : value
    }

    function escapeHtml(value) {
        return String(value ?? "")
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
    }

    function plainToHtml(text) {
        const value = text === undefined || text === null ? "" : String(text)
        // Qt drops the format of an empty paragraph, so an empty body holds a zero-width
        // space: typed paragraphs then inherit the 10 px paragraph spacing.
        if (value === "")
            return '<p style="margin-top:0px;margin-bottom:10px;line-height:120%;">\u200b</p>'
        const paragraphs = value.replace(/\r\n/g, "\n").split(/\n{2,}/)
        const out = []
        for (let i = 0; i < paragraphs.length; ++i) {
            const lines = paragraphs[i].split("\n")
            const htmlLines = []
            for (let j = 0; j < lines.length; ++j)
                htmlLines.push(escapeHtml(lines[j]))
            out.push('<p style="margin-top:0px;margin-bottom:10px;line-height:120%;">' + htmlLines.join("<br>") + "</p>")
        }
        return out.join("")
    }

    function plainBody() {
        if (!editor)
            return ""
        return editor.getText(0, editor.length)
            .replace(/\u200b/g, "")
            .replace(/\u2029/g, "\n\n")
            .replace(/\u2028/g, "\n")
            .replace(/\u00a0/g, " ")
    }

    function recipientDisplay(recipient) {
        if (!recipient)
            return ""
        return recipient.name || recipient.email || ""
    }

    function invalidText(list) {
        if (!list)
            return ""
        for (let i = 0; i < list.length; ++i) {
            if (!list[i].valid)
                return list[i].email || list[i].name || ""
        }
        return ""
    }

    function recipientError(raw) {
        return qsTr("“%1” is not a complete address. Fix it or remove it to send.").arg(raw)
    }

    function recipientKey(list) {
        const norm = normalizeList(list)
        const parts = []
        for (let i = 0; i < norm.length; ++i)
            parts.push((norm[i].name || "") + "<" + (norm[i].email || "") + ">" + (norm[i].valid ? "1" : "0"))
        return parts.join(",")
    }

    function attachmentKey(list) {
        const norm = normalizeAttachments(list)
        const parts = []
        for (let i = 0; i < norm.length; ++i)
            parts.push((norm[i].name || "") + ":" + (Number(norm[i].size) || 0) + ":" + (norm[i].path || ""))
        return parts.join(",")
    }

    function sameContent(data) {
        if (!data)
            return false
        const id = data.id !== undefined && data.id !== null ? String(data.id) : ""
        if (id !== draftId)
            return false
        if ((data.mode || "new") !== draftMode)
            return false
        if (data.from !== undefined && emailOf(data.from) !== emailOf(fromChoice))
            return false
        if (recipientKey(data.to) !== recipientKey(toList))
            return false
        if (recipientKey(data.cc) !== recipientKey(ccList))
            return false
        if (recipientKey(data.bcc) !== recipientKey(bccList))
            return false
        if (String(data.subject ?? "") !== subjectField.text)
            return false
        if (data.body !== undefined && data.body !== null) {
            if (String(data.body) !== plainBody())
                return false
        } else if (data.bodyHtml !== undefined && String(data.bodyHtml) !== editor.text) {
            return false
        }
        if (attachmentKey(data.attachments) !== attachmentKey(attachments))
            return false
        return true
    }

    function adoptDraft(data) {
        if (!ready)
            return
        if (!data) {
            if (draftId !== "" || toList.length > 0 || ccList.length > 0 || bccList.length > 0
                    || subjectField.text !== "" || editor.text !== "" || attachments.length > 0)
                loadDraft({})
            return
        }
        if (sameContent(data)) {
            offline = !!data.offline
            savedAt = Number(data.savedAt) || 0
            undoSendSeconds = Number(data.undoSendSeconds) > 0 ? Number(data.undoSendSeconds) : 5
            if (data.inReplyTo !== undefined)
                inReplyTo = String(data.inReplyTo ?? "")
            if (data.references !== undefined)
                references = String(data.references ?? "")
            if (data.fromChoices?.length) {
                const next = []
                for (let i = 0; i < data.fromChoices.length; ++i)
                    next.push(copyObject(data.fromChoices[i]))
                fromChoices = next
                const currentEmail = emailOf(fromChoice)
                for (let i = 0; i < fromChoices.length; ++i) {
                    if (emailOf(fromChoices[i]) === currentEmail && fromChoices[i].account === fromChoice?.account) {
                        fromChoice = fromChoices[i]
                        break
                    }
                }
            }
            return
        }
        loadDraft(data)
    }

    function loadDraft(data) {
        loading = true
        const value = data || {}
        draftId = value.id !== undefined && value.id !== null ? String(value.id) : ""
        draftMode = value.mode || "new"
        const extras = {}
        const managed = ["id", "mode", "from", "fromChoices", "to", "cc", "bcc", "subject", "body", "bodyHtml",
            "attachments", "offline", "savedAt", "undoSendSeconds", "inReplyTo", "references"]
        for (const key in value) {
            if (!managed.includes(key))
                extras[key] = value[key]
        }
        extraFields = extras

        const choices = []
        if (value.fromChoices?.length) {
            for (let i = 0; i < value.fromChoices.length; ++i)
                choices.push(copyObject(value.fromChoices[i]))
        }
        let chosen = normalizeFrom(value.from, choices)
        if (choices.length === 0 && chosen)
            choices.push(copyObject(chosen))
        fromChoices = choices
        if (chosen) {
            const wanted = emailOf(chosen)
            let matched = false
            for (let i = 0; i < choices.length; ++i) {
                if (wanted !== "" && emailOf(choices[i]) === wanted && choices[i].account === chosen.account) {
                    chosen = choices[i]
                    matched = true
                    break
                }
            }
            if (!matched && choices.length > 0)
                chosen = choices[0]
        }
        fromChoice = chosen

        toList = normalizeList(value.to)
        ccList = normalizeList(value.cc)
        bccList = normalizeList(value.bcc)
        showCc = ccList.length > 0
        showBcc = bccList.length > 0
        subjectField.text = String(value.subject ?? "")
        editor.text = value.bodyHtml ? String(value.bodyHtml) : plainToHtml(value.body ?? "")
        attachments = normalizeAttachments(value.attachments)
        offline = !!value.offline
        savedAt = Number(value.savedAt) || 0
        undoSendSeconds = Number(value.undoSendSeconds) > 0 ? Number(value.undoSendSeconds) : 5
        inReplyTo = String(value.inReplyTo ?? "")
        references = String(value.references ?? "")
        toInput.text = ""
        ccInput.text = ""
        bccInput.text = ""
        paragraphStyle = "paragraph"
        saveTimer.stop()
        loading = false
    }

    function snapshot() {
        const data = {
            id: draftId,
            mode: draftMode,
            from: fromChoice ? copyObject(fromChoice) : null,
            fromChoices: fromChoices.map(item => copyObject(item)),
            to: toList.map(item => copyObject(item)),
            cc: ccList.map(item => copyObject(item)),
            bcc: bccList.map(item => copyObject(item)),
            subject: subjectField.text,
            body: plainBody(),
            bodyHtml: editor.text.replace(/\u200b/g, ""),
            attachments: attachments.map(item => copyObject(item)),
            offline: offline,
            savedAt: savedAt,
            undoSendSeconds: undoSendSeconds,
            inReplyTo: inReplyTo,
            references: references
        }
        for (const key in extraFields) {
            if (!(key in data))
                data[key] = extraFields[key]
        }
        return data
    }

    function scheduleSave() {
        if (!ready || loading)
            return
        saveTimer.restart()
    }

    function flushSave() {
        if (saveTimer.running) {
            saveTimer.stop()
            saveDraft(snapshot())
        }
    }

    function appendRecipients(kind, items) {
        if (!items || items.length === 0)
            return
        if (kind === "to")
            toList = toList.concat(items)
        else if (kind === "cc")
            ccList = ccList.concat(items)
        else if (kind === "bcc")
            bccList = bccList.concat(items)
    }

    function suggest(field, kind) {
        contacts.close()
        contacts.field = field
        contacts.kind = kind
        if (field.text.trim() && fromChoice?.account) Mailbox.suggest(field.text.trim(), fromChoice.account)
    }

    function showSuggestions(event) {
        const field = contacts.field
        if (!field?.activeFocus || event.account !== fromChoice?.account || event.prefix !== field.text.trim()) return
        contacts.close()
        if (!event.items.length) return
        const point = field.mapToItem(root, 0, field.height + 4)
        contacts.x = Math.min(point.x, root.width - contacts.width - 8)
        contacts.y = point.y
        matches.model = event.items
        matches.currentIndex = 0
        contacts.open()
    }

    QQC.Popup {
        id: contacts
        property var field
        property string kind
        function highlight(text) {
            const prefix = field?.text.trim() ?? ""
            const escape = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            if (!prefix || !text.toLowerCase().startsWith(prefix.toLowerCase())) return escape(text)
            return "<b>" + escape(text.slice(0, prefix.length)) + "</b>" + escape(text.slice(prefix.length))
        }
        width: Math.min(root.width - 16, 360)
        height: Math.min(4 * 54, matches.count * 54, root.height - y - 8) + 8
        padding: 4
        focus: false
        function choose(person) {
            close()
            field.text = ""
            root.appendRecipients(kind, [{name: person.name, email: person.email, valid: root.isValidEmail(person.email)}])
            root.scheduleSave()
            field.forceActiveFocus()
        }
        function handle(event) {
            if (!visible) return false
            switch (event.key) {
            case Qt.Key_Down: matches.incrementCurrentIndex(); break
            case Qt.Key_Up: matches.decrementCurrentIndex(); break
            case Qt.Key_Escape: close(); break
            case Qt.Key_Return: case Qt.Key_Enter: case Qt.Key_Tab: choose(matches.model[matches.currentIndex]); break
            default: return false
            }
            event.accepted = true
            return true
        }
        contentItem: ListView {
            id: matches
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            delegate: QQC.ItemDelegate {
                id: person
                required property var modelData
                required property int index
                width: matches.width
                height: 54
                focusPolicy: Qt.NoFocus
                highlighted: index === matches.currentIndex
                background: Rectangle {
                    radius: 4
                    color: person.highlighted ? Qt.alpha(Kirigami.Theme.highlightColor, 0.2) : "transparent"
                }
                onHoveredChanged: if (hovered) matches.currentIndex = index
                onClicked: contacts.choose(modelData)
                Accessible.name: modelData.name + " " + modelData.email
                contentItem: RowLayout {
                    spacing: 10
                    Avatar { size: 32; name: person.modelData.name || person.modelData.email; photoUrl: person.modelData.photoUrl ?? "" }
                    ColumnLayout {
                        spacing: 1
                        QQC.Label { Layout.fillWidth: true; textFormat: Text.StyledText; text: contacts.highlight(person.modelData.name || person.modelData.email); elide: Text.ElideRight }
                        QQC.Label { Layout.fillWidth: true; visible: !!person.modelData.name; textFormat: Text.StyledText; text: contacts.highlight(person.modelData.email); opacity: 0.75; elide: Text.ElideMiddle }
                    }
                }
            }
        }
    }

    function commitInput(kind) {
        contacts.close()
        const input = kind === "to" ? toInput : kind === "cc" ? ccInput : bccInput
        if (!input)
            return
        const raw = input.text.trim()
        if (raw === "")
            return
        const pieces = raw.split(/[,;]+/)
        const items = []
        for (let i = 0; i < pieces.length; ++i) {
            const piece = pieces[i].trim()
            if (piece === "")
                continue
            const recipient = parseRecipient(piece)
            if (recipient)
                items.push(recipient)
        }
        input.text = ""
        if (items.length > 0) {
            appendRecipients(kind, items)
            scheduleSave()
        }
    }

    function removeRecipient(kind, index) {
        if (kind === "to")
            toList = toList.slice(0, index).concat(toList.slice(index + 1))
        else if (kind === "cc")
            ccList = ccList.slice(0, index).concat(ccList.slice(index + 1))
        else if (kind === "bcc")
            bccList = bccList.slice(0, index).concat(bccList.slice(index + 1))
        scheduleSave()
    }

    function toggleCc() {
        showCc = !showCc
        if (showCc)
            Qt.callLater(() => ccInput.forceActiveFocus())
    }

    function toggleBcc() {
        showBcc = !showBcc
        if (showBcc)
            Qt.callLater(() => bccInput.forceActiveFocus())
    }

    function toggleCcBcc() {
        const show = !(showCc || showBcc)
        showCc = show
        showBcc = show
        if (show)
            Qt.callLater(() => ccInput.forceActiveFocus())
    }

    function removeAttachment(index) {
        if (index < 0 || index >= attachments.length)
            return
        attachments = attachments.slice(0, index).concat(attachments.slice(index + 1))
        scheduleSave()
    }

    function addFiles(urls) {
        if (!urls || urls.length === 0)
            return
        const added = []
        const pending = []
        for (let i = 0; i < urls.length; ++i) {
            const url = String(urls[i])
            const name = fileNameFor(url, qsTr("Attachment"))
            const entry = { name: name, size: 0, path: pathFor(url) }
            added.push(entry)
            pending.push({ url: url, name: name, entry: entry })
        }
        attachments = attachments.concat(added)
        scheduleSave()
        for (let i = 0; i < pending.length; ++i)
            statAttachment(pending[i])
    }

    function statAttachment(item) {
        const model = statModelComponent.createObject(root, {
            folder: folderUrlFor(item.url),
            nameFilters: [item.name]
        })
        let done = false
        const finish = () => {
            if (done || !model)
                return
            if (model.count > 0) {
                done = true
                const size = Number(model.get(0, "fileSize"))
                if (isFinite(size) && size > 0) {
                    const updated = []
                    for (let i = 0; i < attachments.length; ++i) {
                        const current = attachments[i]
                        if (current.path === item.entry.path && current.name === item.entry.name)
                            updated.push(Object.assign({}, current, { size: size }))
                        else
                            updated.push(current)
                    }
                    attachments = updated
                    scheduleSave()
                }
                model.destroy()
            } else if (model.status === 1) {
                done = true
                model.destroy()
            }
        }
        model.countChanged.connect(finish)
        model.statusChanged.connect(finish)
        Qt.callLater(finish)
    }

    function validState() {
        const all = toList.concat(ccList, bccList)
        let hasValid = false
        for (let i = 0; i < all.length; ++i) {
            if (!all[i].valid)
                return false
            if (all[i].email)
                hasValid = true
        }
        if (!hasValid)
            return false
        let total = 0
        for (let i = 0; i < attachments.length; ++i)
            total += Number(attachments[i].size) || 0
        return total <= maxAttachmentBytes
    }

    function commitAllPending() {
        commitInput("to")
        commitInput("cc")
        commitInput("bcc")
    }

    function sendNow(mode) {
        commitAllPending()
        if (!validState())
            return
        saveTimer.stop()
        submit(snapshot(), mode || "send", 0)
    }

    function discardNow() {
        saveTimer.stop()
        discard()
    }

    function popOutNow() {
        commitAllPending()
        saveTimer.stop()
        popOutRequested(snapshot())
    }

    function presentScheduleDialog() {
        commitAllPending()
        scheduleDialog.resetSchedule()
        scheduleDialog.open()
    }

    function presentSendMenu() {
        sendMenu.open()
    }

    function openLinkDialog() {
        linkStart = Math.min(editor.selectionStart, editor.selectionEnd)
        linkEnd = Math.max(editor.selectionStart, editor.selectionEnd)
        linkSelectedText = editor.getText(linkStart, linkEnd)
        linkUrlField.text = ""
        linkDialog.open()
        Qt.callLater(() => linkUrlField.forceActiveFocus())
    }

    function confirmLink() {
        const url = linkUrlField.text.trim()
        if (url === "")
            return
        const label = linkSelectedText || url
        editor.forceActiveFocus()
        if (linkEnd > linkStart)
            editor.remove(linkStart, linkEnd)
        editor.insert(linkStart, '<a href="' + escapeHtml(url) + '">' + escapeHtml(label) + "</a>")
        editor.cursorPosition = linkStart + label.length
        linkDialog.close()
        scheduleSave()
    }

    function editFont(change) {
        editor.forceActiveFocus()
        const font = editor.cursorSelection.font
        change(font)
        editor.cursorSelection.font = font
        scheduleSave()
    }

    function toggleBold() {
        editFont(font => { font.bold = !font.bold })
    }

    function toggleItalic() {
        editFont(font => { font.italic = !font.italic })
    }

    function toggleUnderline() {
        editFont(font => { font.underline = !font.underline })
    }

    function setParagraphStyle(key) {
        paragraphStyle = key
        const defaultPoint = Kirigami.Theme.defaultFont.pointSize > 0 ? Kirigami.Theme.defaultFont.pointSize : 10
        editFont(font => {
            if (key === "heading") {
                font.pointSize = defaultPoint + 3
                font.bold = true
                font.italic = false
            } else if (key === "quote") {
                font.pointSize = defaultPoint
                font.bold = false
                font.italic = true
            } else {
                font.pointSize = defaultPoint
                font.bold = false
                font.italic = false
            }
        })
    }

    function prefixLines(prefix, ordered) {
        editor.forceActiveFocus()
        const start = Math.min(editor.selectionStart, editor.selectionEnd)
        const end = Math.max(editor.selectionStart, editor.selectionEnd)
        if (start === end) {
            const before = editor.getText(0, editor.cursorPosition)
            let lineStart = 0
            for (let i = before.length - 1; i >= 0; --i) {
                const code = before.charCodeAt(i)
                if (code === 10 || code === 0x2028 || code === 0x2029) {
                    lineStart = i + 1
                    break
                }
            }
            editor.insert(lineStart, ordered ? "1. " : prefix)
            scheduleSave()
            return
        }
        const selected = editor.getText(start, end)
        const lines = selected.split(/\r\n|\r|\n|\u2028|\u2029/)
        const result = []
        for (let i = 0; i < lines.length; ++i)
            result.push((ordered ? (i + 1) + ". " : prefix) + lines[i])
        const replacement = result.join("\n")
        editor.remove(start, end)
        editor.insert(start, replacement)
        editor.select(start, start + replacement.length)
        scheduleSave()
    }

    function focusEditorAtEnd() {
        editor.forceActiveFocus()
        editor.cursorPosition = editor.length
    }

    Component.onCompleted: {
        ready = true
        loadDraft(draft)
        if (inline || (draftMode !== "new" && draftMode !== ""))
            Qt.callLater(editor.forceActiveFocus)
        else
            Qt.callLater(toInput.forceActiveFocus)
    }

    onDraftChanged: {
        if (ready)
            adoptDraft(draft)
    }

    Component.onDestruction: saveTimer.stop()

    Timer {
        id: saveTimer
        interval: 600
        repeat: false
        onTriggered: root.saveDraft(root.snapshot())
    }

    Component {
        id: statModelComponent
        FolderListModel {
            showFiles: true
            showDirs: false
            showDotAndDotDot: false
            showHidden: true
        }
    }

    FileDialog {
        id: attachDialog
        title: qsTr("Attach Files")
        fileMode: FileDialog.OpenFiles
        onAccepted: root.addFiles(selectedFiles)
    }

    FileDialog {
        id: imageDialog
        title: qsTr("Insert Image")
        fileMode: FileDialog.OpenFiles
        nameFilters: [qsTr("Images (*.png *.jpg *.jpeg *.webp *.gif)")]
        onAccepted: root.addFiles(selectedFiles)
    }

    ComposeSchedule {
        id: scheduleDialog
        formValid: root.validNow
        onScheduled: when => {
            root.commitAllPending()
            if (!root.validState())
                return
            saveTimer.stop()
            root.submit(root.snapshot(), "schedule", when)
        }
    }

    Kirigami.Dialog {
        id: linkDialog
        title: qsTr("Insert Link")
        preferredWidth: 380
        customFooterActions: [
            Kirigami.Action {
                text: qsTr("Insert")
                enabled: linkUrlField.text.trim().length > 0
                onTriggered: root.confirmLink()
            },
            Kirigami.Action {
                text: qsTr("Cancel")
                onTriggered: linkDialog.close()
            }
        ]
        QQC.TextField {
            id: linkUrlField
            objectName: "composeLinkUrl"
            placeholderText: qsTr("https://")
            onAccepted: root.confirmLink()
        }
    }

    ColumnLayout {
        id: mainColumn
        anchors.fill: parent
        spacing: 0

        Kirigami.InlineMessage {
            id: offlineMessage
            Layout.fillWidth: true
            visible: root.offline
            type: Kirigami.MessageType.Information
            position: Kirigami.InlineMessage.Position.Header
            icon.name: "view-refresh"
            text: qsTr("You're offline. Send puts the message in the Outbox until the connection returns.")
        }

        // Header / toolbar
        Rectangle {
            id: headerBar
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            color: root.headerColor
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: root.sepColor
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 4

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: 6
                    Layout.rightMargin: 4
                    text: subjectField.text.length > 0 ? subjectField.text : qsTr("(No subject)")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    font.pixelSize: 15
                    color: root.textColor
                    verticalAlignment: Text.AlignVCenter
                }

                QQC.ToolButton {
                    id: popOutButton
                    objectName: "composePopOutButton"
                    visible: root.inline
                    text: root.narrow ? "" : qsTr("Pop Out")
                    display: root.narrow ? QQC.ToolButton.IconOnly : QQC.ToolButton.TextBesideIcon
                    icon.name: "window-duplicate"
                    icon.width: 16
                    icon.height: 16
                    Accessible.name: qsTr("Pop Out")
                    QQC.ToolTip.text: qsTr("Pop Out")
                    onClicked: root.popOutNow()
                }

                QQC.ToolButton {
                    id: attachButton
                    objectName: "composeAttachButton"
                    text: root.narrow ? "" : qsTr("Attach")
                    display: root.narrow ? QQC.ToolButton.IconOnly : QQC.ToolButton.TextBesideIcon
                    icon.name: "mail-attachment"
                    icon.width: 16
                    icon.height: 16
                    Accessible.name: qsTr("Attach")
                    QQC.ToolTip.text: qsTr("Attach")
                    onClicked: attachDialog.open()
                }

                QQC.ToolButton {
                    id: discardButton
                    objectName: "composeDiscardButton"
                    visible: !root.narrow
                    text: qsTr("Discard")
                    icon.name: "edit-delete"
                    icon.width: 16
                    icon.height: 16
                    Accessible.name: qsTr("Discard")
                    QQC.ToolTip.text: qsTr("Discard")
                    onClicked: root.discardNow()
                }

                QQC.ToolButton {
                    id: overflowButton
                    text: qsTr("More Actions")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "overflow-menu"
                    icon.width: 16
                    icon.height: 16
                    Accessible.name: qsTr("More Actions")
                    QQC.ToolTip.text: qsTr("More Actions")
                    onClicked: overflowMenu.open()
                }

                QQC.Menu {
                    id: overflowMenu
                    QQC.MenuItem {
                        visible: root.inline && root.narrow
                        text: qsTr("Pop Out")
                        icon.name: "window-duplicate"
                        onTriggered: root.popOutNow()
                    }
                    QQC.MenuItem {
                        text: qsTr("Attach…")
                        icon.name: "mail-attachment"
                        onTriggered: attachDialog.open()
                    }
                    QQC.MenuItem {
                        text: qsTr("Discard")
                        icon.name: "edit-delete"
                        onTriggered: root.discardNow()
                    }
                }

                // Custom split Send button (decision log): two ToolButtons in one
                // 1 px frame with a Kirigami.Separator between them. Send is solid
                // highlight blue; disabled it turns flat and dimmed while the arrow,
                // its own tab stop, stays enabled and opens the menu.
                Rectangle {
                    id: splitSend
                    implicitHeight: 30
                    implicitWidth: sendRow.implicitWidth + 2 * sendRow.anchors.margins
                    color: "transparent"
                    radius: 5
                    border.width: 1
                    border.color: root.buttonBorderColor

                    RowLayout {
                        id: sendRow
                        anchors.fill: parent
                        anchors.margins: 3
                        spacing: 0

                        QQC.ToolButton {
                            id: sendButton
                            objectName: "composeSendButton"
                            Layout.fillHeight: true
                            leftPadding: 8
                            rightPadding: 10
                            topPadding: 0
                            bottomPadding: 0
                            text: qsTr("Send")
                            icon.name: "mail-send"
                            enabled: root.validNow
                            Accessible.name: qsTr("Send")
                            QQC.ToolTip.text: qsTr("Send (Ctrl+Return)")
                            QQC.ToolTip.visible: hovered
                            QQC.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onClicked: root.sendNow("send")
                            background: Rectangle {
                                radius: 3
                                color: !sendButton.enabled ? "transparent"
                                    : sendButton.down ? Qt.darker(root.highlightColor, 1.15) : root.highlightColor
                            }
                            contentItem: RowLayout {
                                spacing: 6
                                opacity: sendButton.enabled ? 1 : 0.45
                                Kirigami.Icon {
                                    source: sendButton.icon.name
                                    isMask: true
                                    color: sendButton.enabled ? root.highlightedTextColor : root.textColor
                                    implicitWidth: Kirigami.Units.iconSizes.small
                                    implicitHeight: Kirigami.Units.iconSizes.small
                                }
                                QQC.Label {
                                    text: sendButton.text
                                    color: sendButton.enabled ? root.highlightedTextColor : root.textColor
                                }
                            }
                        }

                        Kirigami.Separator {
                            Layout.fillHeight: true
                            Layout.topMargin: 2
                            Layout.bottomMargin: 2
                            Layout.leftMargin: 2
                            Layout.rightMargin: 2
                        }

                        QQC.ToolButton {
                            id: moreSendButton
                            objectName: "composeMoreSendButton"
                            Layout.fillHeight: true
                            leftPadding: 5
                            rightPadding: 5
                            topPadding: 0
                            bottomPadding: 0
                            text: qsTr("More Send Options")
                            display: QQC.ToolButton.IconOnly
                            icon.name: "go-down"
                            focusPolicy: Qt.TabFocus
                            Accessible.name: qsTr("More Send Options")
                            QQC.ToolTip.text: qsTr("More Send Options")
                            QQC.ToolTip.visible: hovered && !sendMenu.visible
                            QQC.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onClicked: root.presentSendMenu()
                            background: Rectangle {
                                radius: 3
                                color: sendMenu.visible || moreSendButton.hovered || moreSendButton.down ? root.hoverColor : "transparent"
                            }
                            contentItem: Kirigami.Icon {
                                source: "go-down"
                                isMask: true
                                color: root.textColor
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: Kirigami.Units.iconSizes.small
                            }
                        }
                    }
                }
            }
        }

        // Form fields
        Rectangle {
            id: formArea
            Layout.fillWidth: true
            implicitHeight: formColumn.implicitHeight + 1
            color: root.viewColor

            Column {
                id: formColumn
                width: parent.width

                // To
                Item {
                    width: parent.width
                    height: Math.max(40, toRow.implicitHeight + (root.narrow ? 8 : 0))
                    Rectangle {
                        visible: root.invalidText(root.toList) === ""
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                    RowLayout {
                        id: toRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        height: Math.max(40, implicitHeight)
                        spacing: 0
                        QQC.Label {
                            Layout.preferredWidth: 72
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 11
                            leftPadding: 16
                            rightPadding: 0
                            text: qsTr("To")
                            textFormat: Text.PlainText
                            color: root.dimColor
                            elide: Text.ElideRight
                        }
                        Item {
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.max(40, toFlow.implicitHeight + (root.narrow ? 8 : 0))
                            MouseArea {
                                anchors.fill: parent
                                acceptedButtons: Qt.LeftButton
                                onClicked: toInput.forceActiveFocus()
                            }
                            Flow {
                                id: toFlow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.rightMargin: 0
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 5
                                Repeater {
                                    model: root.toList
                                    Kirigami.Chip {
                                        id: toChip
                                        required property int index
                                        required property var modelData
                                        property bool invalid: !modelData.valid
                                        property string chipText: root.recipientDisplay(modelData)
                                        text: chipText
                                        closable: false
                                        implicitHeight: 22
                                        leftPadding: 7
                                        rightPadding: 5
                                        topPadding: 0
                                        bottomPadding: 0
                                        font.pixelSize: 12
                                        implicitWidth: implicitContentWidth + leftPadding + rightPadding
                                        onRemoved: root.removeRecipient("to", index)
                                        background: Rectangle {
                                            color: root.buttonColor
                                            border.width: 1
                                            border.color: root.buttonBorderColor
                                            radius: 4
                                        }
                                        contentItem: RowLayout {
                                            spacing: 5
                                            Kirigami.Icon {
                                                visible: toChip.invalid
                                                source: "dialog-warning"
                                                Layout.preferredWidth: 13
                                                Layout.preferredHeight: 13
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.Label {
                                                text: toChip.chipText
                                                font.pixelSize: 12
                                                color: root.textColor
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                Layout.preferredWidth: Math.min(implicitWidth, 150)
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.ToolButton {
                                                Layout.preferredWidth: 14
                                                Layout.preferredHeight: 14
                                                Layout.alignment: Qt.AlignVCenter
                                                implicitWidth: 14
                                                implicitHeight: 14
                                                padding: 0
                                                display: QQC.ToolButton.IconOnly
                                                opacity: 0.7
                                                contentItem: Kirigami.Icon {
                                                    source: "window-close"
                                                    isMask: true
                                                    color: root.textColor
                                                    implicitWidth: 11
                                                    implicitHeight: 11
                                                }
                                                background: Item {}
                                                Accessible.name: qsTr("Remove %1").arg(toChip.chipText)
                                                onClicked: toChip.removed()
                                            }
                                        }
                                    }
                                }
                                QQC.TextField {
                                    id: toInput
                                    objectName: "composeToInput"
                                    width: root.toList.length === 0 ? Math.max(160, contentWidth + 14) : (toInput.text.length > 0 ? Math.max(56, contentWidth + 14) : 6)
                                    height: 24
                                    padding: 0
                                    leftPadding: 0
                                    rightPadding: 0
                                    topPadding: 0
                                    bottomPadding: 0
                                    placeholderText: root.toList.length === 0 ? qsTr("Name or email") : ""
                                    color: root.textColor
                                    placeholderTextColor: root.dimColor
                                    selectByMouse: true
                                    background: Item {}
                                    onTextEdited: root.suggest(this, "to")
                                    onEditingFinished: root.commitInput("to")
                                    Keys.onPressed: event => {
                                        if (contacts.handle(event)) return
                                        if (event.key === Qt.Key_Comma || event.key === Qt.Key_Semicolon) {
                                            root.commitInput("to")
                                            event.accepted = true
                                        } else if (event.key === Qt.Key_Tab) {
                                            root.commitInput("to")
                                        } else if (event.key === Qt.Key_Space && toInput.text.indexOf("@") >= 0) {
                                            root.commitInput("to")
                                            event.accepted = true
                                        }
                                    }
                                }
                            }
                        }
                        RowLayout {
                            id: toButtons
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 5
                            Layout.rightMargin: root.narrow ? 10 : 12
                            spacing: 0
                            visible: !root.narrow
                            QQC.ToolButton {
                                text: qsTr("Cc")
                                flat: true
                                Accessible.name: qsTr("Show Cc")
                                onClicked: root.toggleCc()
                            }
                            QQC.ToolButton {
                                text: qsTr("Bcc")
                                flat: true
                                Accessible.name: qsTr("Show Bcc")
                                onClicked: root.toggleBcc()
                            }
                        }
                        QQC.ToolButton {
                            visible: root.narrow
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 5
                            Layout.rightMargin: 10
                            text: qsTr("Cc/Bcc")
                            flat: true
                            Accessible.name: qsTr("Show Cc and Bcc")
                            onClicked: root.toggleCcBcc()
                        }
                    }
                }

                // Invalid recipient error under To
                Item {
                    width: parent.width
                    visible: root.invalidText(root.toList) !== ""
                    height: visible ? toErrorLayout.implicitHeight + 12 : 0
                    RowLayout {
                        id: toErrorLayout
                        x: 72
                        width: parent.width - 72 - (root.narrow ? 10 : 12)
                        anchors.top: parent.top
                        spacing: 6
                        Kirigami.Icon {
                            source: "dialog-warning"
                            Layout.preferredWidth: 15
                            Layout.preferredHeight: 15
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 0
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            text: root.recipientError(root.invalidText(root.toList))
                            textFormat: Text.PlainText
                            color: root.negativeColor
                            font.pixelSize: 12
                            wrapMode: Text.Wrap
                        }
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                }

                // Cc
                Item {
                    width: parent.width
                    visible: root.showCc
                    height: visible ? Math.max(40, ccRow.implicitHeight + (root.narrow ? 8 : 0)) : 0
                    Rectangle {
                        visible: root.invalidText(root.ccList) === ""
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                    RowLayout {
                        id: ccRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        height: Math.max(40, implicitHeight)
                        spacing: 0
                        QQC.Label {
                            Layout.preferredWidth: 72
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 11
                            leftPadding: 16
                            rightPadding: 0
                            text: qsTr("Cc")
                            textFormat: Text.PlainText
                            color: root.dimColor
                            elide: Text.ElideRight
                        }
                        Item {
                            Layout.fillWidth: true
                            Layout.rightMargin: root.narrow ? 10 : 12
                            Layout.preferredHeight: Math.max(40, ccFlow.implicitHeight + (root.narrow ? 8 : 0))
                            MouseArea {
                                anchors.fill: parent
                                acceptedButtons: Qt.LeftButton
                                onClicked: ccInput.forceActiveFocus()
                            }
                            Flow {
                                id: ccFlow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 5
                                Repeater {
                                    model: root.ccList
                                    Kirigami.Chip {
                                        id: ccChip
                                        required property int index
                                        required property var modelData
                                        property bool invalid: !modelData.valid
                                        property string chipText: root.recipientDisplay(modelData)
                                        text: chipText
                                        closable: false
                                        implicitHeight: 22
                                        leftPadding: 7
                                        rightPadding: 5
                                        topPadding: 0
                                        bottomPadding: 0
                                        font.pixelSize: 12
                                        implicitWidth: implicitContentWidth + leftPadding + rightPadding
                                        onRemoved: root.removeRecipient("cc", index)
                                        background: Rectangle {
                                            color: root.buttonColor
                                            border.width: 1
                                            border.color: root.buttonBorderColor
                                            radius: 4
                                        }
                                        contentItem: RowLayout {
                                            spacing: 5
                                            Kirigami.Icon {
                                                visible: ccChip.invalid
                                                source: "dialog-warning"
                                                Layout.preferredWidth: 13
                                                Layout.preferredHeight: 13
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.Label {
                                                text: ccChip.chipText
                                                font.pixelSize: 12
                                                color: root.textColor
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                Layout.preferredWidth: Math.min(implicitWidth, 150)
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.ToolButton {
                                                Layout.preferredWidth: 14
                                                Layout.preferredHeight: 14
                                                Layout.alignment: Qt.AlignVCenter
                                                implicitWidth: 14
                                                implicitHeight: 14
                                                padding: 0
                                                display: QQC.ToolButton.IconOnly
                                                opacity: 0.7
                                                contentItem: Kirigami.Icon {
                                                    source: "window-close"
                                                    isMask: true
                                                    color: root.textColor
                                                    implicitWidth: 11
                                                    implicitHeight: 11
                                                }
                                                background: Item {}
                                                Accessible.name: qsTr("Remove %1").arg(ccChip.chipText)
                                                onClicked: ccChip.removed()
                                            }
                                        }
                                    }
                                }
                                QQC.TextField {
                                    id: ccInput
                                    objectName: "composeCcInput"
                                    width: root.ccList.length === 0 ? Math.max(120, contentWidth + 14) : (ccInput.text.length > 0 ? Math.max(56, contentWidth + 14) : 6)
                                    height: 24
                                    padding: 0
                                    leftPadding: 0
                                    rightPadding: 0
                                    topPadding: 0
                                    bottomPadding: 0
                                    color: root.textColor
                                    selectByMouse: true
                                    background: Item {}
                                    onTextEdited: root.suggest(this, "cc")
                                    onEditingFinished: root.commitInput("cc")
                                    Keys.onPressed: event => {
                                        if (contacts.handle(event)) return
                                        if (event.key === Qt.Key_Comma || event.key === Qt.Key_Semicolon) {
                                            root.commitInput("cc")
                                            event.accepted = true
                                        } else if (event.key === Qt.Key_Space && ccInput.text.indexOf("@") >= 0) {
                                            root.commitInput("cc")
                                            event.accepted = true
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Invalid recipient error under Cc
                Item {
                    width: parent.width
                    visible: root.showCc && root.invalidText(root.ccList) !== ""
                    height: visible ? ccErrorLayout.implicitHeight + 12 : 0
                    RowLayout {
                        id: ccErrorLayout
                        x: 72
                        width: parent.width - 72 - (root.narrow ? 10 : 12)
                        anchors.top: parent.top
                        spacing: 6
                        Kirigami.Icon {
                            source: "dialog-warning"
                            Layout.preferredWidth: 15
                            Layout.preferredHeight: 15
                            Layout.alignment: Qt.AlignTop
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            text: root.recipientError(root.invalidText(root.ccList))
                            textFormat: Text.PlainText
                            color: root.negativeColor
                            font.pixelSize: 12
                            wrapMode: Text.Wrap
                        }
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                }

                // Bcc
                Item {
                    width: parent.width
                    visible: root.showBcc
                    height: visible ? Math.max(40, bccRow.implicitHeight + (root.narrow ? 8 : 0)) : 0
                    Rectangle {
                        visible: root.invalidText(root.bccList) === ""
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                    RowLayout {
                        id: bccRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        height: Math.max(40, implicitHeight)
                        spacing: 0
                        QQC.Label {
                            Layout.preferredWidth: 72
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 11
                            leftPadding: 16
                            rightPadding: 0
                            text: qsTr("Bcc")
                            textFormat: Text.PlainText
                            color: root.dimColor
                            elide: Text.ElideRight
                        }
                        Item {
                            Layout.fillWidth: true
                            Layout.rightMargin: root.narrow ? 10 : 12
                            Layout.preferredHeight: Math.max(40, bccFlow.implicitHeight + (root.narrow ? 8 : 0))
                            MouseArea {
                                anchors.fill: parent
                                acceptedButtons: Qt.LeftButton
                                onClicked: bccInput.forceActiveFocus()
                            }
                            Flow {
                                id: bccFlow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 5
                                Repeater {
                                    model: root.bccList
                                    Kirigami.Chip {
                                        id: bccChip
                                        required property int index
                                        required property var modelData
                                        property bool invalid: !modelData.valid
                                        property string chipText: root.recipientDisplay(modelData)
                                        text: chipText
                                        closable: false
                                        implicitHeight: 22
                                        leftPadding: 7
                                        rightPadding: 5
                                        topPadding: 0
                                        bottomPadding: 0
                                        font.pixelSize: 12
                                        implicitWidth: implicitContentWidth + leftPadding + rightPadding
                                        onRemoved: root.removeRecipient("bcc", index)
                                        background: Rectangle {
                                            color: root.buttonColor
                                            border.width: 1
                                            border.color: root.buttonBorderColor
                                            radius: 4
                                        }
                                        contentItem: RowLayout {
                                            spacing: 5
                                            Kirigami.Icon {
                                                visible: bccChip.invalid
                                                source: "dialog-warning"
                                                Layout.preferredWidth: 13
                                                Layout.preferredHeight: 13
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.Label {
                                                text: bccChip.chipText
                                                font.pixelSize: 12
                                                color: root.textColor
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                Layout.preferredWidth: Math.min(implicitWidth, 150)
                                                Layout.alignment: Qt.AlignVCenter
                                            }
                                            QQC.ToolButton {
                                                Layout.preferredWidth: 14
                                                Layout.preferredHeight: 14
                                                Layout.alignment: Qt.AlignVCenter
                                                implicitWidth: 14
                                                implicitHeight: 14
                                                padding: 0
                                                display: QQC.ToolButton.IconOnly
                                                opacity: 0.7
                                                contentItem: Kirigami.Icon {
                                                    source: "window-close"
                                                    isMask: true
                                                    color: root.textColor
                                                    implicitWidth: 11
                                                    implicitHeight: 11
                                                }
                                                background: Item {}
                                                Accessible.name: qsTr("Remove %1").arg(bccChip.chipText)
                                                onClicked: bccChip.removed()
                                            }
                                        }
                                    }
                                }
                                QQC.TextField {
                                    id: bccInput
                                    objectName: "composeBccInput"
                                    width: root.bccList.length === 0 ? Math.max(120, contentWidth + 14) : (bccInput.text.length > 0 ? Math.max(56, contentWidth + 14) : 6)
                                    height: 24
                                    padding: 0
                                    leftPadding: 0
                                    rightPadding: 0
                                    topPadding: 0
                                    bottomPadding: 0
                                    color: root.textColor
                                    selectByMouse: true
                                    background: Item {}
                                    onTextEdited: root.suggest(this, "bcc")
                                    onEditingFinished: root.commitInput("bcc")
                                    Keys.onPressed: event => {
                                        if (contacts.handle(event)) return
                                        if (event.key === Qt.Key_Comma || event.key === Qt.Key_Semicolon) {
                                            root.commitInput("bcc")
                                            event.accepted = true
                                        } else if (event.key === Qt.Key_Space && bccInput.text.indexOf("@") >= 0) {
                                            root.commitInput("bcc")
                                            event.accepted = true
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Invalid recipient error under Bcc
                Item {
                    width: parent.width
                    visible: root.showBcc && root.invalidText(root.bccList) !== ""
                    height: visible ? bccErrorLayout.implicitHeight + 12 : 0
                    RowLayout {
                        id: bccErrorLayout
                        x: 72
                        width: parent.width - 72 - (root.narrow ? 10 : 12)
                        anchors.top: parent.top
                        spacing: 6
                        Kirigami.Icon {
                            source: "dialog-warning"
                            Layout.preferredWidth: 15
                            Layout.preferredHeight: 15
                            Layout.alignment: Qt.AlignTop
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            text: root.recipientError(root.invalidText(root.bccList))
                            textFormat: Text.PlainText
                            color: root.negativeColor
                            font.pixelSize: 12
                            wrapMode: Text.Wrap
                        }
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                }

                // Subject
                Item {
                    width: parent.width
                    height: 40
                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.sepColor
                    }
                    RowLayout {
                        anchors.fill: parent
                        spacing: 0
                        QQC.Label {
                            Layout.preferredWidth: 72
                            Layout.preferredHeight: 40
                            leftPadding: 16
                            rightPadding: 0
                            text: qsTr("Subject")
                            textFormat: Text.PlainText
                            color: root.dimColor
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                        }
                        QQC.TextField {
                            id: subjectField
                            objectName: "composeSubject"
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.rightMargin: root.narrow ? 10 : 12
                            padding: 0
                            leftPadding: 0
                            rightPadding: 0
                            topPadding: 0
                            bottomPadding: 0
                            verticalAlignment: TextInput.AlignVCenter
                            color: root.textColor
                            placeholderTextColor: root.dimColor
                            selectByMouse: true
                            background: Item {}
                            onTextChanged: {
                                if (root.ready && !root.loading)
                                    root.scheduleSave()
                            }
                        }
                    }
                }
                // From
                Item {
                    width: parent.width
                    height: 40
                    RowLayout {
                        anchors.fill: parent
                        spacing: 0
                        QQC.Label {
                            Layout.preferredWidth: 72
                            Layout.preferredHeight: 40
                            leftPadding: 16
                            rightPadding: 0
                            text: qsTr("From")
                            textFormat: Text.PlainText
                            color: root.dimColor
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                        }
                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.rightMargin: root.narrow ? 10 : 12
                            QQC.Button {
                                id: fromCombo
                                anchors.verticalCenter: parent.verticalCenter
                                Accessible.name: qsTr("Send From")
                                enabled: root.fromOptions.length > 1
                                implicitHeight: 28
                                leftPadding: 8
                                rightPadding: 8
                                topPadding: 0
                                bottomPadding: 0
                                Layout.maximumWidth: parent.width
                                width: Math.min(implicitWidth, parent.width)
                                onClicked: fromMenu.open()
                                background: Rectangle {
                                    radius: 5
                                    color: root.buttonColor
                                    border.width: 1
                                    border.color: root.buttonBorderColor
                                }
                                contentItem: RowLayout {
                                    spacing: 8
                                    Avatar {
                                        visible: !!root.fromChoice
                                        Layout.preferredWidth: 18
                                        Layout.preferredHeight: 18
                                        size: 18
                                        photoUrl: root.fromChoice?.photoUrl ?? ""
                                        name: root.fromChoice ? (root.fromChoice.name || root.fromChoice.email || "") : ""
                                    }
                                    QQC.Label {
                                        Layout.fillWidth: true
                                        text: root.fromChoice
                                            ? (root.fromChoice.name && root.fromChoice.email
                                                ? root.fromChoice.name + " <" + root.fromChoice.email + ">"
                                                : (root.fromChoice.email || root.fromChoice.name || ""))
                                            : qsTr("No account")
                                        textFormat: Text.PlainText
                                        color: root.textColor
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }
                                    Kirigami.Icon {
                                        source: "go-down"
                                        color: root.textColor
                                        Layout.preferredWidth: 16
                                        Layout.preferredHeight: 16
                                    }
                                }
                                QQC.Menu {
                                    id: fromMenu
                                    width: Math.min(406, root.width - 20)
                                    x: Math.min(0, fromCombo.parent.width - width)
                                    y: fromCombo.height
                                    Repeater {
                                        model: root.fromOptions[root.fromIndex] ? [root.fromOptions[root.fromIndex]].concat(root.fromOptions) : []
                                        delegate: QQC.MenuItem {
                                            id: choice
                                            required property int index
                                            required property var modelData
                                            readonly property bool first: index === 1 || (index > 1 && root.fromOptions[index - 2].raw.account !== modelData.raw.account)
                                            topPadding: first ? 30 : 5
                                            bottomPadding: 5
                                            text: modelData.label
                                            Kirigami.Separator { visible: choice.first; width: parent.width; y: 3 }
                                            QQC.Label {
                                                visible: choice.first
                                                x: choice.leftPadding; y: 7
                                                width: choice.availableWidth
                                                text: root.accounts.find(a => a.key === choice.modelData.raw.account)?.displayName ?? ""
                                                textFormat: Text.PlainText
                                                elide: Text.ElideMiddle
                                                font.bold: true
                                                font.pixelSize: 12
                                            }
                                            contentItem: RowLayout {
                                                spacing: 8
                                                Avatar {
                                                    name: choice.modelData.name || choice.modelData.email
                                                    photoUrl: choice.modelData.raw.photoUrl ?? ""
                                                    size: 22
                                                    border.color: choice.modelData.raw.tint ?? "transparent"
                                                    border.width: 2
                                                }
                                                QQC.Label {
                                                    Layout.fillWidth: true
                                                    textFormat: Text.PlainText
                                                    text: choice.text
                                                    elide: Text.ElideMiddle
                                                }
                                                Kirigami.Icon {
                                                    visible: choice.index === 0 || choice.index === root.fromIndex + 1
                                                    source: "dialog-ok"
                                                    implicitWidth: 16; implicitHeight: 16
                                                }
                                            }
                                            onTriggered: {
                                                fromMenu.close()
                                                root.fromChoice = modelData.raw
                                                root.scheduleSave()
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: root.sepColor
        }

        Kirigami.InlineMessage {
            id: oversizeMessage
            Layout.fillWidth: true
            visible: root.oversize
            type: Kirigami.MessageType.Error
            position: Kirigami.InlineMessage.Position.Header
            icon.name: "dialog-warning"
            icon.color: root.negativeColor
            text: qsTr("Attachments add up to <b>%1</b>. Gmail rejects messages over 25 MB.").arg(root.formatBytes(root.attachmentTotalBytes))
            // Keep the action column reserved while the message reflows during a resize.
            rightPadding: removeOffender.implicitWidth + Kirigami.Units.largeSpacing
            QQC.Button {
                id: removeOffender
                anchors.right: parent.right
                anchors.rightMargin: Kirigami.Units.smallSpacing
                anchors.verticalCenter: parent.verticalCenter
                text: root.offenderIndex >= 0 && root.offenderIndex < root.attachments.length
                    ? qsTr("Remove %1").arg(root.attachments[root.offenderIndex].name)
                    : qsTr("Remove Attachment")
                onClicked: root.removeAttachment(root.offenderIndex)
            }
        }

        // Formatting toolbar
        Rectangle {
            id: formatBar
            Layout.fillWidth: true
            Layout.preferredHeight: 37
            color: root.windowColor
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: root.sepColor
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 2

                QQC.ComboBox {
                    model: [
                        { key: "paragraph", label: qsTr("Paragraph") },
                        { key: "heading", label: qsTr("Heading") },
                        { key: "quote", label: qsTr("Quote") }
                    ]
                    textRole: "label"
                    currentIndex: 0
                    implicitHeight: 26
                    onActivated: index => {
                        if (index >= 0 && index < model.length)
                            root.setParagraphStyle(model[index].key)
                    }
                }

                Rectangle {
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 20
                    Layout.leftMargin: 2
                    Layout.rightMargin: 2
                    Layout.alignment: Qt.AlignVCenter
                    color: root.sepColor
                }

                QQC.ToolButton {
                    id: boldButton
                    text: "B"
                    font.bold: true
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Bold")
                    QQC.ToolTip.text: qsTr("Bold")
                    onClicked: root.toggleBold()
                }
                QQC.ToolButton {
                    id: italicButton
                    text: "I"
                    font.italic: true
                    font.family: "serif"
                    font.pixelSize: 15
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Italic")
                    QQC.ToolTip.text: qsTr("Italic")
                    onClicked: root.toggleItalic()
                }
                QQC.ToolButton {
                    id: underlineButton
                    text: "U"
                    font.underline: true
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Underline")
                    QQC.ToolTip.text: qsTr("Underline")
                    onClicked: root.toggleUnderline()
                }

                Rectangle {
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 20
                    Layout.leftMargin: 2
                    Layout.rightMargin: 2
                    Layout.alignment: Qt.AlignVCenter
                    color: root.sepColor
                }

                QQC.ToolButton {
                    id: linkButton
                    text: qsTr("Insert Link")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "link"
                    icon.width: 16
                    icon.height: 16
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Insert Link")
                    QQC.ToolTip.text: qsTr("Insert Link")
                    onClicked: root.openLinkDialog()
                }
                QQC.ToolButton {
                    id: bulletListButton
                    text: qsTr("Bulleted List")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "format-list-unordered"
                    icon.width: 16
                    icon.height: 16
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Bulleted List")
                    QQC.ToolTip.text: qsTr("Bulleted List")
                    onClicked: root.prefixLines("• ", false)
                }
                QQC.ToolButton {
                    id: orderedListButton
                    visible: !root.narrow
                    text: qsTr("Numbered List")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "format-list-ordered"
                    icon.width: 16
                    icon.height: 16
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Numbered List")
                    QQC.ToolTip.text: qsTr("Numbered List")
                    onClicked: root.prefixLines("1. ", true)
                }
                QQC.ToolButton {
                    id: quoteButton
                    visible: !root.narrow
                    text: qsTr("Quote")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "format-text-blockquote"
                    icon.width: 16
                    icon.height: 16
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Quote")
                    QQC.ToolTip.text: qsTr("Quote")
                    onClicked: root.prefixLines("> ", false)
                }
                QQC.ToolButton {
                    id: imageButton
                    visible: !root.narrow
                    text: qsTr("Insert Image")
                    display: QQC.ToolButton.IconOnly
                    icon.name: "insert-image"
                    icon.width: 16
                    icon.height: 16
                    flat: true
                    implicitWidth: 30
                    implicitHeight: 28
                    Accessible.name: qsTr("Insert Image")
                    QQC.ToolTip.text: qsTr("Insert Image")
                    onClicked: imageDialog.open()
                }
                Item { Layout.fillWidth: true }
            }
        }

        // Editor and attachment chips
        Rectangle {
            id: editorArea
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: root.inline ? 140 : 120
            color: root.viewColor

            Flickable {
                id: editorFlick
                anchors.fill: parent
                contentWidth: width
                contentHeight: Math.max(editorColumn.implicitHeight, height)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                QQC.ScrollBar.vertical: QQC.ScrollBar {}

            MouseArea {
                width: editorFlick.width
                height: Math.max(editorColumn.height, editorFlick.height)
                acceptedButtons: Qt.LeftButton
                onClicked: root.focusEditorAtEnd()
            }

            ColumnLayout {
                id: editorColumn
                width: editorFlick.width
                spacing: 0

                QQC.TextArea {
                    id: editor
                    objectName: "composeBody"
                    Layout.fillWidth: true
                    Layout.leftMargin: 18
                    Layout.rightMargin: 18
                    Layout.topMargin: 14
                    Layout.bottomMargin: 6
                    Layout.minimumHeight: 24
                    padding: 0
                    textFormat: TextEdit.RichText
                    wrapMode: TextEdit.Wrap
                    selectByMouse: true
                    persistentSelection: false
                    color: root.textColor
                    selectionColor: root.highlightColor
                    selectedTextColor: root.highlightedTextColor
                    // The empty body is a zero-width space (see plainToHtml), so draw the placeholder here.
                    QQC.Label {
                        visible: editor.length === 0 || (editor.length === 1 && editor.getText(0, 1) === "\u200b")
                        text: qsTr("Write your message…")
                        color: root.dimColor
                        font: editor.font
                    }
                    background: Rectangle { color: "transparent" }
                    onTextChanged: {
                        if (root.ready && !root.loading)
                            root.scheduleSave()
                    }
                    onLinkActivated: link => { /* Links are edited, not followed, in the composer. */ }
                }

                Flow {
                    id: attachmentsFlow
                    visible: root.attachments.length > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: 18
                    Layout.rightMargin: 18
                    Layout.topMargin: 6
                    Layout.bottomMargin: 14
                    spacing: 6

                    Repeater {
                        model: root.attachments
                        Rectangle {
                            id: attachmentChip
                            required property int index
                            required property var modelData
                            readonly property bool bad: root.oversize && index === root.offenderIndex
                            implicitHeight: 26
                            implicitWidth: attachmentRow.implicitWidth + 14
                            radius: 4
                            color: root.buttonColor
                            border.width: 1
                            border.color: bad ? root.negativeColor : root.buttonBorderColor

                            RowLayout {
                                id: attachmentRow
                                anchors.centerIn: parent
                                spacing: 5
                                Kirigami.Icon {
                                    source: "mail-attachment"
                                    color: root.textColor
                                    Layout.preferredWidth: 13
                                    Layout.preferredHeight: 13
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                QQC.Label {
                                    text: attachmentChip.modelData.name
                                    font.pixelSize: 12
                                    color: root.textColor
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    Layout.preferredWidth: Math.min(implicitWidth, 280)
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                QQC.Label {
                                    text: root.formatBytes(attachmentChip.modelData.size)
                                    font.pixelSize: 12
                                    color: attachmentChip.bad ? root.negativeColor : root.dimColor
                                    textFormat: Text.PlainText
                                    Layout.alignment: Qt.AlignVCenter
                                }
                                QQC.ToolButton {
                                    Layout.preferredWidth: 14
                                    Layout.preferredHeight: 14
                                    Layout.alignment: Qt.AlignVCenter
                                    implicitWidth: 14
                                    implicitHeight: 14
                                    padding: 0
                                    display: QQC.ToolButton.IconOnly
                                    opacity: 0.7
                                    contentItem: Kirigami.Icon {
                                        source: "window-close"
                                        isMask: true
                                        color: root.textColor
                                        implicitWidth: 11
                                        implicitHeight: 11
                                    }
                                    background: Item {}
                                    Accessible.name: qsTr("Remove %1").arg(attachmentChip.modelData.name)
                                    onClicked: root.removeAttachment(attachmentChip.index)
                                }
                            }
                        }
                    }
                }
            }
            }
        }

        // Footer
        Rectangle {
            id: footerBar
            Layout.fillWidth: true
            Layout.preferredHeight: footerRow.implicitHeight + 16
            color: root.windowColor
            Rectangle {
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: root.sepColor
            }
            RowLayout {
                id: footerRow
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                anchors.topMargin: 8
                anchors.bottomMargin: 8
                spacing: 8

                QQC.Label {
                    visible: !root.offline
                    Layout.fillWidth: !root.offline
                    text: root.savedText
                    textFormat: Text.PlainText
                    font.pixelSize: 12
                    color: root.dimColor
                    elide: Text.ElideRight
                }

                RowLayout {
                    visible: root.offline
                    Layout.fillWidth: root.offline
                    spacing: 6
                    Kirigami.Icon {
                        source: "checkmark"
                        color: root.textColor
                        Layout.preferredWidth: 15
                        Layout.preferredHeight: 15
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 1
                    }
                    QQC.Label {
                        text: qsTr("Saved on this computer")
                        font.pixelSize: 12
                        color: root.textColor
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        Layout.preferredWidth: Math.min(implicitWidth, Math.max(80, root.width * 0.30))
                        Layout.alignment: Qt.AlignTop
                    }
                    QQC.Label {
                        text: qsTr("· Goes to Gmail when you're back online")
                        font.pixelSize: 12
                        color: root.dimColor
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                    }
                }

                RowLayout {
                    visible: !root.narrow
                    spacing: 4
                    Layout.alignment: Qt.AlignVCenter

                    Rectangle {
                        implicitHeight: 18
                        implicitWidth: ctrlLabel.implicitWidth + 8
                        radius: 3
                        color: root.buttonColor
                        border.width: 1
                        border.color: root.buttonBorderColor
                        QQC.Label {
                            id: ctrlLabel
                            anchors.centerIn: parent
                            text: qsTr("Ctrl")
                            font.pixelSize: 11
                            color: root.textColor
                            textFormat: Text.PlainText
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            height: 1
                            color: root.buttonBorderColor
                        }
                    }
                    QQC.Label {
                        text: "+"
                        font.pixelSize: 11
                        color: root.dimColor
                        textFormat: Text.PlainText
                    }
                    Rectangle {
                        implicitHeight: 18
                        implicitWidth: returnLabel.implicitWidth + 8
                        radius: 3
                        color: root.buttonColor
                        border.width: 1
                        border.color: root.buttonBorderColor
                        QQC.Label {
                            id: returnLabel
                            anchors.centerIn: parent
                            text: qsTr("Return")
                            font.pixelSize: 11
                            color: root.textColor
                            textFormat: Text.PlainText
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            height: 1
                            color: root.buttonBorderColor
                        }
                    }
                    QQC.Label {
                        text: qsTr("to send")
                        font.pixelSize: 12
                        color: root.dimColor
                        textFormat: Text.PlainText
                        Layout.leftMargin: 2
                    }
                }
            }
        }
    }

    QQC.Menu {
        id: sendMenu
        parent: root
        width: 210
        x: root.width - width - 8
        y: headerBar.y + headerBar.height
        onAboutToShow: currentIndex = 0
        QQC.MenuItem {
            text: qsTr("Send Later…")
            icon.name: "clock"
            onTriggered: root.presentScheduleDialog()
        }
        QQC.MenuItem {
            text: qsTr("Send and Archive")
            icon.name: "archive-insert"
            enabled: root.validNow
            onTriggered: root.sendNow("sendAndArchive")
        }
    }

    Shortcut {
        sequence: "Ctrl+Return"
        enabled: root.ready && root.validNow
        onActivated: root.sendNow("send")
    }
}
