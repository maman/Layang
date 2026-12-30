// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// A rounded FormCard-style surface. Kirigami Addons' FormCard only rounds its
// corners when its width exceeds maximumWidth; the mockup uses rounded cards at
// every width, so settings pages use this small wrapper with the same View
// colour set and delegate layout contract.
Item {
    id: root

    default property alias content: column.data
    property real radius: 6
    property bool showBorder: true
    readonly property bool dark: Kirigami.Theme.backgroundColor.hslLightness < 0.5

    Layout.fillWidth: true
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false

    implicitHeight: column.implicitHeight + 2

    Rectangle {
        id: background
        anchors.fill: parent
        radius: root.radius
        color: Kirigami.Theme.backgroundColor
        border.width: root.showBorder ? 1 : 0
        border.color: Qt.alpha(Kirigami.Theme.textColor, root.dark ? 0.13 : 0.16)
    }

    ColumnLayout {
        id: column
        anchors.fill: parent
        anchors.margins: 1
        spacing: 0

        // FormCard delegates round their hover and focus backgrounds when
        // their immediate parent exposes this property.
        readonly property bool _roundCorners: true
    }
}
