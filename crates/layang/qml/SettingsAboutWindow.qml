// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: window

    property var aboutData: ({})
    property string appIconSource: ""
    signal backRequested()

    readonly property bool narrow: width < 640

    onVisibleChanged: {
        if (visible)
            Qt.callLater(() => aboutPage.forceActiveFocus())
    }

    Shortcut {
        sequence: "Escape"
        enabled: window.narrow
        onActivated: {
            window.backRequested()
            window.close()
        }
    }

    visible: false
    width: 820
    height: 540
    minimumWidth: 360
    minimumHeight: 360
    title: qsTr("About %1 — Layang").arg(aboutData?.displayName ?? "Layang")
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    pageStack.initialPage: Kirigami.Page {
        padding: 0
        background: Rectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            Rectangle {
                visible: window.narrow
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                Kirigami.Theme.colorSet: Kirigami.Theme.Header
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 6
                    anchors.rightMargin: 6
                    spacing: 4

                    QQC2.ToolButton {
                        icon.name: "go-previous"
                        display: QQC2.AbstractButton.IconOnly
                        text: qsTr("Back")
                        Accessible.name: qsTr("Back")
                        flat: true
                        implicitWidth: 30
                        implicitHeight: 30
                        onClicked: {
                            window.backRequested()
                            window.close()
                        }
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        textFormat: Text.PlainText
                        text: qsTr("About %1").arg(window.aboutData?.displayName ?? "Layang")
                        elide: Text.ElideRight
                        font.pixelSize: 17
                    }
                }

                Kirigami.Separator {
                    anchors.bottom: parent.bottom
                    width: parent.width
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                SettingsAboutPage {
                    id: aboutPage
                    anchors.fill: parent
                    aboutData: window.aboutData
                    appIconSource: window.appIconSource
                }
            }
        }
    }
}
