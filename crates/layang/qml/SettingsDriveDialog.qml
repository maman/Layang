// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: dialog

    property string accountName: ""
    property string accountEmail: ""
    property int accountIndex: 1
    property int accountCount: 1
    property string url: ""
    signal cancelRequested()

    title: qsTr("Allow Drive Access")
    preferredWidth: 500
    showCloseButton: false
    closePolicy: QQC2.Popup.CloseOnEscape
    modal: true

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    readonly property color dividerColor: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
    readonly property color frameColor: Qt.alpha(Kirigami.Theme.textColor, 0.25)

    onRejected: dialog.cancelRequested()

    background: Kirigami.ShadowedRectangle {
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor
        radius: 7
        border.width: 1
        border.color: dialog.frameColor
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
                text: dialog.title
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
                onClicked: dialog.reject()
            }
        }
    }

    Item {
        implicitWidth: 1
        implicitHeight: contentColumn.implicitHeight
        height: implicitHeight

        ColumnLayout {
            id: contentColumn
            width: parent.width
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18
                Layout.topMargin: 4
                Layout.bottomMargin: 14
                spacing: 14

                Spinner {
                    running: dialog.visible
                    thickness: 3
                    implicitWidth: 36
                    implicitHeight: 36
                    Layout.alignment: Qt.AlignVCenter
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    QQC2.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: qsTr("Waiting for %1 to allow access in the browser…").arg(dialog.accountName)
                        font.bold: true
                        wrapMode: Text.Wrap
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: qsTr("%1 · account %2 of %3. Google asks each account in turn.")
                            .arg(dialog.accountEmail).arg(dialog.accountIndex).arg(dialog.accountCount)
                        color: Kirigami.Theme.disabledTextColor
                        wrapMode: Text.Wrap
                    }
                }
            }

            QQC2.Label {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18
                Layout.bottomMargin: 4
                textFormat: Text.PlainText
                text: qsTr("Browser didn't open? Copy the link and paste it into any browser.")
                wrapMode: Text.Wrap
                font.pixelSize: 13
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18
                Layout.bottomMargin: 16
                implicitHeight: 32
                radius: 4
                color: Kirigami.Theme.backgroundColor
                border.width: 1
                border.color: dialog.dividerColor
                Kirigami.Theme.colorSet: Kirigami.Theme.View
                Kirigami.Theme.inherit: false

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    spacing: 6

                    Kirigami.Icon {
                        source: "link"
                        color: Kirigami.Theme.disabledTextColor
                        implicitWidth: 16
                        implicitHeight: 16
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: dialog.url
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: 12
                        elide: Text.ElideRight
                        maximumLineCount: 1
                    }
                }
            }

            TextEdit {
                id: clipboard
                visible: false
                width: 0
                height: 0
            }
        }
    }

    footer: Item {
        implicitHeight: 52

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: dialog.dividerColor
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            anchors.topMargin: 10
            anchors.bottomMargin: 10
            spacing: 6

            Item { Layout.fillWidth: true }

            QQC2.Button {
                text: qsTr("Copy Link")
                icon.name: "link"
                enabled: dialog.url.length > 0
                onClicked: {
                    clipboard.text = dialog.url
                    clipboard.selectAll()
                    clipboard.copy()
                    dialog.linkCopied()
                }
            }

            QQC2.Button {
                text: qsTr("Cancel")
                onClicked: dialog.reject()
            }
        }
    }

    signal linkCopied()
}
