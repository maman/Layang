// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/**
 * First-download progress header for the thread list (mockup screen 32).
 * Drop into the existing ThreadList header: the sidebar, list header and
 * placeholder rows stay the app's own components.
 */
QQC.Control {
    id: progress

    property int done: 0
    property int total: 0

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color secondary: palette.placeholderText
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)

    function formatCount(value) {
        const n = Math.max(0, Math.round(Number(value) || 0));
        return String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    }

    implicitWidth: 360
    implicitHeight: content.implicitHeight + topPadding + bottomPadding + 1
    padding: 0
    leftPadding: 14
    rightPadding: 14
    topPadding: 10
    bottomPadding: 10
    Accessible.name: qsTr("Downloading recent mail, %1 of about %2").arg(formatCount(done)).arg(formatCount(total))

    background: Item {
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: progress.divider
        }
    }

    contentItem: ColumnLayout {
        id: content
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Spinner {
                running: true
                thickness: 2
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }

            QQC.Label {
                Layout.fillWidth: true
                text: qsTr("Downloading recent mail")
                color: progress.palette.windowText
                font.pixelSize: 12
                font.bold: true
                elide: Text.ElideRight
            }

            QQC.Label {
                text: qsTr("%1 of about %2").arg(progress.formatCount(progress.done)).arg(progress.formatCount(progress.total))
                color: progress.secondary
                font.pixelSize: 12
            }
        }

        QQC.ProgressBar {
            id: bar
            Layout.fillWidth: true
            Layout.topMargin: 6
            implicitHeight: 4
            padding: 0
            from: 0
            to: progress.total > 0 ? progress.total : 1
            value: Math.min(progress.done, progress.total > 0 ? progress.total : 0)

            background: null

            contentItem: Item {
                implicitHeight: 4
                Rectangle {
                    anchors.fill: parent
                    radius: 2
                    color: Qt.tint(progress.palette.base, Qt.alpha(progress.palette.highlight, 0.22))
                }
                Rectangle {
                    width: bar.visualPosition * parent.width
                    height: parent.height
                    radius: 2
                    color: progress.palette.highlight
                    visible: width > 0
                }
            }
        }

        QQC.Label {
            Layout.topMargin: 6
            Layout.fillWidth: true
            text: qsTr("Newest first. You can read and search what has arrived.")
            color: progress.secondary
            font.pixelSize: 12
            wrapMode: Text.Wrap
        }
    }
}
