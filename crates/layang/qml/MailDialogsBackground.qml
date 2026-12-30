// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.ShadowedRectangle {
    id: root
    readonly property bool dark: palette.window.hslLightness < 0.5
    color: palette.window
    radius: 7
    border.width: 1
    border.color: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)
    shadow.size: 16
    shadow.yOffset: 4
    shadow.xOffset: 0
    shadow.color: Qt.rgba(0, 0, 0, dark ? 0.5 : 0.32)
}
