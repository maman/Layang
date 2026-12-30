// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Screen 18, Sign In Again, opened from the warning banner's Sign In.
OnboardingDialog {
    id: root

    // {name, email, kind, color, initials}
    property var person: ({})

    signal signIn()
    signal dismissed()

    // A named account reads "the Work Account"; otherwise the address stands alone.
    title: person.name && person.name !== person.email ? qsTr("Sign In to the %1 Account Again").arg(person.name)
        : qsTr("Sign In to %1 Again").arg(person.email || person.name)
    onOpened: reauthPrimary.forceActiveFocus()

    Item {
        implicitWidth: 0
        implicitHeight: reauthContent.implicitHeight + 4 + 14

        ColumnLayout {
            id: reauthContent
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 18
            anchors.rightMargin: 18
            anchors.topMargin: 4
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: 14
                spacing: 14

                Rectangle {
                    Layout.preferredWidth: 38
                    Layout.preferredHeight: 38
                    Layout.alignment: Qt.AlignVCenter
                    radius: 19
                    color: root.person.color

                    QQC.Label {
                        anchors.centerIn: parent
                        text: root.person.initials
                        color: "#ffffff"
                        font.pixelSize: 14
                        font.bold: true
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 0

                    QQC.Label {
                        Layout.fillWidth: true
                        text: root.person.name
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        lineHeight: 1.06
                        color: root.textColor
                        font.pixelSize: 13
                        font.bold: true
                    }

                    QQC.Label {
                        Layout.fillWidth: true
                        visible: root.person.name !== root.person.email
                        text: root.person.email
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        lineHeight: 1.06
                        color: root.secondary
                        font.pixelSize: 12
                    }
                }
            }

            QQC.Label {
                Layout.fillWidth: true
                Layout.bottomMargin: 10
                text: qsTr("Google ended this sign-in. That happens after a password change, or when your organization's admin asks for it.")
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: root.textColor
                font.pixelSize: 13
            }

            QQC.Label {
                Layout.fillWidth: true
                text: qsTr("Mail you already downloaded stays readable. New mail and your changes wait until you sign in.")
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: root.textColor
                font.pixelSize: 13
            }
        }
    }

    footer: OnboardingFooter {
        OnboardingButton {
            id: reauthPrimary
            text: qsTr("Sign In with Browser")
            primary: true
            onClicked: root.signIn()
        }
        OnboardingButton {
            text: qsTr("Later")
            onClicked: root.dismissed()
        }
    }
}
