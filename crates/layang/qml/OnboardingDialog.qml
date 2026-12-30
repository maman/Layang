// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigami.dialogs as KDialogs
import org.kde.kirigami.primitives as KirigamiPrimitives

// The frame the Kirigami.Dialog account dialogs (15–18) share.
Kirigami.Dialog {
    id: dialog

    readonly property color textColor: palette.windowText
    readonly property color secondary: palette.placeholderText
    readonly property color viewColor: palette.base
    readonly property color negativeColor: Kirigami.Theme.negativeTextColor
    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(textColor, dark ? 0.13 : 0.16)
    readonly property color controlBorder: Qt.alpha(textColor, dark ? 0.22 : 0.28)

    padding: 0

    header: KDialogs.DialogHeader {
        dialog: dialog
        leftPadding: 19
        rightPadding: 10
        topPadding: 13
        bottomPadding: 9

        contentItem: RowLayout {
            spacing: 4

            QQC.Label {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignVCenter
                text: dialog.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Kirigami.Theme.textColor
                font.pointSize: 12.5
            }

            QQC.ToolButton {
                Layout.alignment: Qt.AlignRight | Qt.AlignTop
                implicitWidth: 26
                implicitHeight: 26
                padding: 0
                icon.name: hovered ? "window-close" : "window-close-symbolic"
                display: QQC.AbstractButton.IconOnly
                visible: dialog.showCloseButton
                Accessible.name: qsTr("Close")
                onClicked: dialog.reject()
            }
        }
    }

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
}
