// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigami.primitives as KirigamiPrimitives

// Screen 19, Remove Account: irreversible for the local copy, so it confirms.
Kirigami.PromptDialog {
    id: root

    // {name, email, kind, color, initials}
    property var person: ({})

    readonly property string warningSource: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgd2lkdGg9IjE2IiBoZWlnaHQ9IjE2Ij4KICA8cGF0aCBkPSJNOCAxLjUgMTUgMTRIMXpNOCA2djRNOCAxMS41di41IiBmaWxsPSJub25lIiBzdHJva2U9IiNmNjc0MDAiIHN0cm9rZS13aWR0aD0iMS4yNSIgc3Ryb2tlLWxpbmVjYXA9InJvdW5kIiBzdHJva2UtbGluZWpvaW49InJvdW5kIi8+Cjwvc3ZnPgo="

    signal removeConfirmed()
    signal dismissed()

    dialogType: Kirigami.PromptDialog.Warning
    showCloseButton: false
    title: ""
    subtitle: ""
    iconName: ""
    contentPadding: 0
    contentTopPadding: 2
    contentBottomPadding: 12
    contentLeftPadding: 22
    contentRightPadding: 22

    background: KirigamiPrimitives.ShadowedRectangle {
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor
        radius: 7
        shadow.size: 18
        shadow.color: Qt.rgba(0, 0, 0, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.5 : 0.24)
        shadow.yOffset: 5
        border.width: 1
        border.color: {
            const c = Kirigami.Theme.textColor;
            return Qt.rgba(c.r, c.g, c.b, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.22 : 0.28);
        }
    }

    QQC.Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.42)
    }

    header: Item {
        implicitWidth: removeHeading.implicitWidth
        implicitHeight: removeHeading.implicitHeight + 19 + 4

        RowLayout {
            id: removeHeading
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 22
            anchors.rightMargin: 18
            anchors.topMargin: 19
            spacing: 8

            Image {
                source: root.warningSource
                sourceSize.width: 44
                sourceSize.height: 44
                Layout.preferredWidth: 22
                Layout.preferredHeight: 22
                Layout.alignment: Qt.AlignVCenter
                fillMode: Image.PreserveAspectFit
                smooth: true
            }

            Kirigami.Heading {
                Layout.fillWidth: true
                text: root.person.name && root.person.name !== root.person.email
                    ? qsTr("Remove the %1 Account?").arg(root.person.name) : qsTr("Remove %1?").arg(root.person.email || root.person.name)
                wrapMode: Text.WordWrap
                level: 2
            }
        }
    }

    Item {
        implicitWidth: 0
        implicitHeight: removeContent.implicitHeight
        Layout.fillWidth: true
        Layout.preferredWidth: 0

        ColumnLayout {
            id: removeContent
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: 8

            QQC.Label {
                Layout.fillWidth: true
                text: qsTr("Mail downloaded to this computer for %1 is deleted.").arg(root.person.email || root.person.name)
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: Kirigami.Theme.textColor
                font.pixelSize: 13
            }

            QQC.Label {
                Layout.fillWidth: true
                textFormat: Text.StyledText
                text: qsTr("<b>Your mail stays in Gmail.</b> You can add the account again at any time.")
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: Kirigami.Theme.textColor
                font.pixelSize: 13
            }
        }
    }

    footer: OnboardingFooter {
        separator: false
        topPadding: 4
        bottomPadding: 11
        OnboardingButton {
            text: qsTr("Remove Account")
            iconName: "edit-delete"
            onClicked: root.removeConfirmed()
        }
        OnboardingButton {
            text: qsTr("Cancel")
            onClicked: root.dismissed()
        }
    }
}
