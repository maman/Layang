// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.PromptDialog {
    id: root
    property string heading: ""
    property string bodyText: ""
    property string boldText: ""
    property string afterBoldText: ""
    property string checkboxText: ""
    property bool checkboxChecked: true
    property string confirmText: ""
    property string confirmIcon: ""
    property int dialogWidth: 440
    property var payload: ({})
    property alias checkboxItem: archiveBox

    signal confirmed(var data)

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)

    function openWith(data) {
        data = data || {}
        heading = data.heading || ""
        bodyText = data.bodyText || ""
        boldText = data.boldText || ""
        afterBoldText = data.afterBoldText || ""
        checkboxText = data.checkboxText || ""
        checkboxChecked = data.checkboxChecked !== undefined ? !!data.checkboxChecked : true
        confirmText = data.confirmText || qsTr("OK")
        confirmIcon = data.confirmIcon || ""
        dialogWidth = data.dialogWidth || 440
        payload = data.payload || {}
        Qt.callLater(() => {
            if (archiveBox)
                archiveBox.checked = root.checkboxChecked
        })
        open()
    }

    function escapeHtml(value) {
        return String(value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
    }

    function confirm() {
        const out = Object.assign({}, payload)
        if (checkboxText.length > 0)
            out.archive = archiveBox ? archiveBox.checked : checkboxChecked
        confirmed(out)
        close()
    }

    dialogType: Kirigami.PromptDialog.Warning
    title: ""
    subtitle: ""
    iconName: ""
    contentPadding: 0
    preferredWidth: dialogWidth
    maximumWidth: parent ? Math.max(0, parent.width - 24) : dialogWidth
    modal: true
    QQC.Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.42) }
    padding: 0
    header: null
    background: MailDialogsBackground {}
    footer: QQC.Control {
        implicitHeight: 44
        padding: 0
        leftPadding: 12
        rightPadding: 12
        topPadding: 4
        bottomPadding: 10
        background: null
        contentItem: RowLayout {
            spacing: 6
            Item { Layout.fillWidth: true }
            MailDialogsButton {
                text: root.confirmText
                iconName: root.confirmIcon
                onClicked: root.confirm()
            }
            MailDialogsButton {
                text: qsTr("Cancel")
                onClicked: root.close()
            }
        }
    }

    Item {
        id: mainItem
        Layout.fillWidth: true
        implicitWidth: root.dialogWidth
        implicitHeight: promptColumn.implicitHeight

        ColumnLayout {
            id: promptColumn
            width: parent.width
            spacing: 0

            MailDialogsHeader {
                dialog: root
                title: root.heading
                warning: true
                showCloseButton: false
                Layout.fillWidth: true
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 22
                Layout.rightMargin: 22
                Layout.topMargin: 2
                Layout.bottomMargin: 14
                spacing: 10

                QQC.Label {
                    visible: root.bodyText.length > 0
                    Layout.fillWidth: true
                    text: root.bodyText
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    lineHeight: 1.17
                    color: palette.windowText
                    font.pixelSize: 13
                }

                QQC.Label {
                    visible: root.boldText.length > 0 || root.afterBoldText.length > 0
                    Layout.fillWidth: true
                    textFormat: Text.StyledText
                    text: "<b>" + root.escapeHtml(root.boldText) + "</b>" + root.escapeHtml(root.afterBoldText)
                    wrapMode: Text.Wrap
                    lineHeight: 1.17
                    color: palette.windowText
                    font.pixelSize: 13
                }

                QQC.CheckBox {
                    id: archiveBox
                    visible: root.checkboxText.length > 0
                    Layout.fillWidth: true
                    text: root.checkboxText
                    padding: 0
                    spacing: 10
                    indicator: MailDialogsCheckIndicator {
                        x: 0
                        y: archiveBox.contentItem && archiveBox.contentItem.height > 24
                            ? 0
                            : Math.round((archiveBox.availableHeight - height) / 2)
                        checkState: archiveBox.checked ? Qt.Checked : Qt.Unchecked
                    }
                    contentItem: QQC.Label {
                        leftPadding: 16 + 10
                        text: archiveBox.text
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        lineHeight: 1.17
                        color: palette.windowText
                        font.pixelSize: 13
                    }
                }
            }
        }
    }
}
