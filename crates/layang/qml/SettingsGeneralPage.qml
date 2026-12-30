// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page

    property bool narrow: false
    property string account: ""
    signal action(string name, var data)

    readonly property string commandText: "xdg-mime default io.github.maman.Layang.desktop x-scheme-handler/mailto"

    function copyCommand() {
        clipboard.text = commandText
        clipboard.selectAll()
        clipboard.copy()
        const hostWindow = page.QQC2.ApplicationWindow.window
        if (hostWindow && hostWindow.showPassiveNotification)
            hostWindow.showPassiveNotification(qsTr("Command copied to clipboard"), "short")
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    clip: true
    contentWidth: availableWidth
    contentHeight: contentRoot.height
    QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    background: Rectangle {
        color: Kirigami.Theme.backgroundColor
    }

    Item {
        id: contentRoot
        width: page.availableWidth
        height: column.implicitHeight + 4 + (page.narrow ? 14 : 18)

        ColumnLayout {
            id: column
            x: Math.round((parent.width - width) / 2)
            y: 4
            width: Math.min(parent.width - 2 * (page.narrow ? 10 : 18), 540)
            spacing: 0

            SettingsSectionHeader {
                text: qsTr("Default Email App")
            }

            SettingsCard {
                FormCard.AbstractFormDelegate {
                    Layout.fillWidth: true
                    background: null
                    horizontalPadding: 14
                    verticalPadding: 10

                    contentItem: GridLayout {
                        id: linksGrid
                        columns: page.narrow ? 1 : 2
                        columnSpacing: 14
                        rowSpacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: qsTr("Open email links with Layang")
                                wrapMode: Text.Wrap
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.StyledText
                                text: qsTr("Layang can't make itself the default, because the Flatpak sandbox doesn't allow it. In <b>System Settings › Default Applications</b>, set <b>Email client</b> to Layang. Then mailto: links in your browser and other apps open a new message here.")
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }
                        }

                        QQC2.Button {
                            Layout.alignment: page.narrow ? Qt.AlignLeft : (Qt.AlignVCenter | Qt.AlignRight)
                            text: qsTr("Open System Settings")
                            icon.name: "configure"
                            onClicked: page.action("openSystemSettings", {
                                module: "kcm_componentchooser",
                                account: page.account
                            })
                        }
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.AbstractFormDelegate {
                    Layout.fillWidth: true
                    background: null
                    horizontalPadding: 14
                    verticalPadding: 10

                    contentItem: GridLayout {
                        columns: page.narrow ? 1 : 2
                        columnSpacing: 14
                        rowSpacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: qsTr("Or run this in a terminal")
                                wrapMode: Text.Wrap
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.topMargin: 6
                                Layout.bottomMargin: 2
                                implicitHeight: commandLabel.implicitHeight + 12
                                radius: 4
                                color: Kirigami.Theme.backgroundColor
                                border.width: 1
                                border.color: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
                                Kirigami.Theme.colorSet: Kirigami.Theme.Window
                                Kirigami.Theme.inherit: false

                                QQC2.Label {
                                    id: commandLabel
                                    x: 8
                                    y: 6
                                    width: parent.width - 16
                                    textFormat: Text.PlainText
                                    text: page.commandText
                                    wrapMode: Text.Wrap
                                    font.family: "Noto Sans Mono"
                                    font.pixelSize: 12
                                }
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.StyledText
                                text: qsTr("Layang's desktop file is <b>io.github.maman.Layang.desktop</b>.")
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }
                        }

                        QQC2.Button {
                            Layout.alignment: page.narrow ? Qt.AlignLeft : (Qt.AlignVCenter | Qt.AlignRight)
                            text: qsTr("Copy")
                            icon.name: "link"
                            onClicked: page.copyCommand()
                        }
                    }
                }
            }
        }
    }

    TextEdit {
        id: clipboard
        visible: false
        width: 0
        height: 0
    }
}
