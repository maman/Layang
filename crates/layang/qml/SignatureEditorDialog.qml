// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: root

    property string account: ""
    property var sendAs: []
    property int currentSendAs: 0
    property string signatureHtml: ""
    property bool addToNew: true
    property bool addToReplies: false
    property bool savedToGmail: false
    property bool saving: false
    property string errorText: ""

    property bool _dirty: false
    property bool _loading: false
    property string pendingFormat: ""

    signal action(string name, var data)

    readonly property color borderColor: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
    readonly property color frameColor: Qt.alpha(Kirigami.Theme.textColor, 0.25)
    readonly property var sendAsNames: {
        let names = []
        for (let i = 0; i < sendAs.length; ++i)
            names.push(sendAsLabel(sendAs[i]))
        return names
    }
    readonly property string currentEmail: sendAsEmail(currentSendAs)
    readonly property string statusText: {
        if (errorText.length > 0)
            return errorText
        if (saving)
            return qsTr("Saving…")
        if (_dirty)
            return qsTr("Not saved yet")
        if (savedToGmail)
            return qsTr("Saved to Gmail")
        return ""
    }
    readonly property bool statusError: errorText.length > 0

    function sendAsLabel(item) {
        if (item === undefined || item === null)
            return ""
        if (typeof item === "string")
            return item
        const name = item.name ?? item.displayName ?? ""
        const email = item.email ?? ""
        if (name.length > 0 && email.length > 0)
            return name + " <" + email + ">"
        return name.length > 0 ? name : email
    }

    function sendAsEmail(index) {
        if (index < 0 || index >= sendAs.length)
            return ""
        const item = sendAs[index]
        if (typeof item === "string") {
            const match = item.match(/<([^>]+)>/)
            return match ? match[1] : item
        }
        return item.email ?? ""
    }

    function loadDraft() {
        _loading = true
        editor.text = root.signatureHtml
        initialDocument = editor.text
        addNewBox.checked = root.addToNew
        addRepliesBox.checked = root.addToReplies
        _loading = false
        _dirty = false
    }

    property string initialDocument: ""
    function signatureFragment() {
        if (editor.text === initialDocument) return signatureHtml
        if (!editor.length) return ""
        // QTextDocument exports a complete document, including Qt's stylesheet.
        return editor.text.replace(/^[\s\S]*?<body\b[^>]*>/i, "").replace(/<\/body>[\s\S]*$/i, "").trim()
    }

    function loadSendAs() {
        if (sendAsCombo.count === 0) {
            sendAsCombo.currentIndex = -1
            return
        }
        sendAsCombo.currentIndex = Math.max(0, Math.min(root.sendAs.length - 1, root.currentSendAs))
    }

    function markSaved() {
        savedToGmail = true
        _dirty = false
    }

    function escapeHtml(value) {
        return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    }

    function applyTag(tag) {
        const start = editor.selectionStart
        const end = editor.selectionEnd
        if (start === end)
            return
        const plain = editor.getText(start, end)
        const escaped = escapeHtml(plain)
        editor.remove(start, end)
        editor.insert(start, "<" + tag + ">" + escaped + "</" + tag + ">")
        editor.select(start, start + plain.length)
        _dirty = true
    }

    function beginLink() {
        pendingFormat = "link"
        urlField.text = "https://"
        urlField.forceActiveFocus()
    }

    function beginImage() {
        pendingFormat = "image"
        urlField.text = "https://"
        urlField.forceActiveFocus()
    }

    function insertLinkOrImage() {
        const url = urlField.text.trim()
        if (url.length === 0)
            return
        const start = editor.selectionStart
        const end = editor.selectionEnd
        const safeUrl = url.replace(/"/g, "&quot;")
        if (pendingFormat === "link") {
            if (start !== end) {
                const plain = editor.getText(start, end)
                editor.remove(start, end)
                editor.insert(start, "<a href=\"" + safeUrl + "\">" + escapeHtml(plain) + "</a>")
                editor.select(start, start + plain.length)
            } else {
                editor.insert(start, "<a href=\"" + safeUrl + "\">" + escapeHtml(url) + "</a>")
            }
        } else if (pendingFormat === "image") {
            editor.insert(start, "<img src=\"" + safeUrl + "\" alt=\"\">")
        }
        _dirty = true
        pendingFormat = ""
        editor.forceActiveFocus()
    }

    title: qsTr("Edit Signature")
    preferredWidth: 600
    showCloseButton: false
    closePolicy: QQC2.Popup.CloseOnEscape
    modal: true

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    onOpened: {
        loadSendAs()
        loadDraft()
        pendingFormat = ""
    }

    onSignatureHtmlChanged: {
        if (!_dirty) {
            _loading = true
            editor.text = root.signatureHtml
            _loading = false
        }
    }

    onAddToNewChanged: addNewBox.checked = addToNew
    onAddToRepliesChanged: addRepliesBox.checked = addToReplies
    onSavedToGmailChanged: {
        if (savedToGmail)
            _dirty = false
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
    }

    ColumnLayout {
        id: contentColumn
        implicitWidth: 0
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.topMargin: 4
            Layout.bottomMargin: 12
            spacing: 12

            QQC2.Label {
                text: qsTr("For")
                textFormat: Text.PlainText
            }

            QQC2.ComboBox {
                id: sendAsCombo
                Layout.fillWidth: true
                model: root.sendAsNames
                onActivated: index => {
                    root.currentSendAs = index
                    root._dirty = false
                    root.action("loadSignature", {
                        account: root.account,
                        email: root.sendAsEmail(index),
                        index: index
                    })
                }
            }
        }

        Rectangle {
            id: editorFrame
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.bottomMargin: 12
            implicitHeight: frameColumn.implicitHeight + 2
            radius: 5
            border.width: 1
            border.color: root.frameColor
            clip: true
            color: Kirigami.Theme.backgroundColor
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false

            ColumnLayout {
                id: frameColumn
                x: 1
                y: 1
                width: parent.width - 2
                spacing: 0

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 36
                    color: Kirigami.Theme.backgroundColor

                    Rectangle {
                        anchors.bottom: parent.bottom
                        width: parent.width
                        height: 1
                        color: root.borderColor
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 2

                        QQC2.ToolButton {
                            implicitWidth: 30
                            implicitHeight: 28
                            text: "B"
                            font.bold: true
                            Accessible.name: qsTr("Bold")
                            onClicked: root.applyTag("b")
                        }

                        QQC2.ToolButton {
                            implicitWidth: 30
                            implicitHeight: 28
                            text: "I"
                            font.italic: true
                            Accessible.name: qsTr("Italic")
                            onClicked: root.applyTag("i")
                        }

                        QQC2.ToolButton {
                            implicitWidth: 30
                            implicitHeight: 28
                            text: "U"
                            font.underline: true
                            Accessible.name: qsTr("Underline")
                            onClicked: root.applyTag("u")
                        }

                        Rectangle {
                            implicitWidth: 1
                            implicitHeight: 20
                            color: root.borderColor
                            Layout.leftMargin: 2
                            Layout.rightMargin: 2
                        }

                        QQC2.ToolButton {
                            implicitWidth: 30
                            implicitHeight: 28
                            icon.name: "link"
                            text: qsTr("Insert Link")
                            display: QQC2.AbstractButton.IconOnly
                            Accessible.name: text
                            onClicked: root.beginLink()
                        }

                        QQC2.ToolButton {
                            implicitWidth: 30
                            implicitHeight: 28
                            icon.name: "insert-image"
                            text: qsTr("Insert Image")
                            display: QQC2.AbstractButton.IconOnly
                            Accessible.name: text
                            onClicked: root.beginImage()
                        }

                        Item { Layout.fillWidth: true }
                    }
                }

                Rectangle {
                    id: editorSurface
                    Layout.fillWidth: true
                    implicitHeight: Math.max(120, editor.implicitHeight)
                    color: Kirigami.Theme.backgroundColor
                    Kirigami.Theme.colorSet: Kirigami.Theme.View
                    Kirigami.Theme.inherit: false

                    QQC2.TextArea {
                        id: editor
                        anchors.fill: parent
                        textFormat: TextEdit.RichText
                        wrapMode: TextEdit.Wrap
                        padding: 12
                        background: null
                        selectByMouse: true
                        onTextChanged: {
                            if (!root._loading)
                                root._dirty = true
                        }
                    }
                }
            }
        }

        RowLayout {
            visible: root.pendingFormat.length > 0
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.bottomMargin: 12
            spacing: 6

            QQC2.TextField {
                id: urlField
                Layout.fillWidth: true
                placeholderText: root.pendingFormat === "image" ? qsTr("Image URL") : qsTr("Link URL")
                onAccepted: root.insertLinkOrImage()
            }

            QQC2.Button {
                text: qsTr("Insert")
                highlighted: true
                onClicked: root.insertLinkOrImage()
            }

            QQC2.Button {
                text: qsTr("Cancel")
                onClicked: root.pendingFormat = ""
            }
        }

        ColumnLayout {
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.bottomMargin: 16
            spacing: 8

            QQC2.CheckBox {
                id: addNewBox
                padding: 0
                spacing: 10
                indicator: MailDialogsCheckIndicator {
                    x: addNewBox.leftPadding
                    y: Math.round((addNewBox.height - height) / 2)
                    checkState: addNewBox.checkState
                }
                contentItem: QQC2.Label {
                    leftPadding: addNewBox.indicator.width + addNewBox.spacing
                    text: addNewBox.text
                    textFormat: Text.PlainText
                    verticalAlignment: Text.AlignVCenter
                }
                text: qsTr("Add to new messages")
                onToggled: root._dirty = true
            }

            QQC2.CheckBox {
                id: addRepliesBox
                padding: 0
                spacing: 10
                indicator: MailDialogsCheckIndicator {
                    x: addRepliesBox.leftPadding
                    y: Math.round((addRepliesBox.height - height) / 2)
                    checkState: addRepliesBox.checkState
                }
                contentItem: QQC2.Label {
                    leftPadding: addRepliesBox.indicator.width + addRepliesBox.spacing
                    text: addRepliesBox.text
                    textFormat: Text.PlainText
                    verticalAlignment: Text.AlignVCenter
                }
                text: qsTr("Add to replies and forwards")
                onToggled: root._dirty = true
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

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 6
                spacing: 6

                Kirigami.Icon {
                    visible: root.statusText.length > 0
                    source: root.statusError ? "warning" : (root.saving ? "view-refresh" : "checkmark")
                    color: root.statusError ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                    implicitWidth: 16
                    implicitHeight: 16
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    text: root.statusText
                    color: root.statusError ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
            }

            MailDialogsButton {
                text: qsTr("Save")
                primary: true
                Accessible.defaultButton: true
                enabled: !root.saving && root.sendAs.length > 0
                onClicked: root.action("saveSignature", {
                    account: root.account,
                    email: root.currentEmail,
                    index: root.currentSendAs,
                    html: root.signatureFragment(),
                    addToNew: addNewBox.checked,
                    addToReplies: addRepliesBox.checked
                })
            }

            MailDialogsButton {
                text: qsTr("Cancel")
                onClicked: root.reject()
            }
        }
    }
}
