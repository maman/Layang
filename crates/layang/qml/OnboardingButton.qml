// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// The framed button the account dialogs (15–19) use.
QQC.Button {
    id: button

    property bool primary: false
    property string iconName: ""

    implicitWidth: Math.max(60, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 30
    leftPadding: 10
    rightPadding: 10
    topPadding: 0
    bottomPadding: 0
    padding: 0
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    font.pixelSize: 13
    Accessible.name: text

    background: Rectangle {
        radius: 5
        color: {
            if (button.pressed)
                return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, 0.30));
            if (button.hovered)
                return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, button.primary ? 0.28 : 0.14));
            if (button.primary)
                return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, 0.22));
            return button.palette.button;
        }
        border.width: 1
        border.color: {
            if (button.primary || button.visualFocus)
                return button.palette.highlight;
            const c = button.palette.windowText;
            return Qt.rgba(c.r, c.g, c.b, button.palette.window.hslLightness < 0.5 ? 0.22 : 0.28);
        }
        opacity: button.enabled ? 1 : 0.45
    }

    contentItem: RowLayout {
        spacing: 6

        Kirigami.Icon {
            visible: button.iconName !== ""
            source: button.iconName
            color: button.palette.buttonText
            Layout.preferredWidth: 16
            Layout.preferredHeight: 16
            Layout.alignment: Qt.AlignVCenter
        }

        QQC.Label {
            text: button.text
            color: button.palette.buttonText
            font: button.font
        }
    }
}
