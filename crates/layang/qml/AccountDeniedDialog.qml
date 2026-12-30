// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Screen 17, Add Account: Access Not Granted.
OnboardingDialog {
    id: root

    signal tryAgain()
    signal dismissed()

    title: qsTr("Gmail Access Not Granted")
    onOpened: deniedPrimary.forceActiveFocus()

    Item {
        implicitWidth: 0
        implicitHeight: deniedContent.implicitHeight + 9 + 16

        ColumnLayout {
            id: deniedContent
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 18
            anchors.rightMargin: 18
            anchors.topMargin: 9
            spacing: 0

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.topMargin: 4
                Layout.leftMargin: 8
                Layout.rightMargin: 8
                visible: true
                type: Kirigami.MessageType.Error
                icon.source: Qt.resolvedUrl("OnboardingWarningIcon.svg")
                icon.color: root.negativeColor
                topPadding: 7
                bottomPadding: 7
                text: qsTr("You signed in, but the box that lets Layang use your Gmail was not ticked. Layang can't work without it.")
            }

            QQC.Label {
                Layout.fillWidth: true
                Layout.topMargin: 12
                Layout.bottomMargin: 5
                text: qsTr("On Google's page, tick this box before you press Continue:")
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: root.textColor
                font.pixelSize: 12
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.max(35, deniedCheckRow.implicitHeight + 16)
                radius: 4
                color: root.viewColor
                border.width: 1
                border.color: root.divider

                RowLayout {
                    id: deniedCheckRow
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    spacing: 10

                    Rectangle {
                        Layout.preferredWidth: 16
                        Layout.preferredHeight: 16
                        Layout.alignment: Qt.AlignVCenter
                        radius: 3
                        color: root.viewColor
                        border.width: 1
                        border.color: root.controlBorder
                    }

                    QQC.Label {
                        Layout.fillWidth: true
                        text: qsTr("Read, compose and send emails from your Gmail account")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 2
                        wrapMode: Text.Wrap
                        lineHeight: 1.06
                        color: root.textColor
                        font.pixelSize: 13
                    }

                    Kirigami.Icon {
                        source: "go-previous"
                        color: root.negativeColor
                        Layout.preferredWidth: 16
                        Layout.preferredHeight: 16
                        Layout.alignment: Qt.AlignVCenter
                    }
                }
            }
        }
    }

    footer: OnboardingFooter {
        OnboardingButton {
            id: deniedPrimary
            text: qsTr("Try Again")
            primary: true
            onClicked: root.tryAgain()
        }
        OnboardingButton {
            text: qsTr("Cancel")
            onClicked: root.dismissed()
        }
    }
}
