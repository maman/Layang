// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Account dialog footer: a separator, then right-aligned buttons.
QQC.Control {
    id: footer

    property bool separator: true
    default property alias buttons: row.data

    leftPadding: 12
    rightPadding: 12
    topPadding: 10
    bottomPadding: 10
    padding: 0
    implicitWidth: row.implicitWidth + leftPadding + rightPadding
    implicitHeight: row.implicitHeight + topPadding + bottomPadding + (separator ? 1 : 0)

    background: Item {
        Rectangle {
            visible: footer.separator
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: {
                const c = footer.palette.windowText;
                return Qt.rgba(c.r, c.g, c.b, footer.palette.window.hslLightness < 0.5 ? 0.13 : 0.16);
            }
        }
    }

    contentItem: RowLayout {
        id: row
        spacing: 6

        Item {
            Layout.fillWidth: true
        }
    }
}
