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
    property bool syncSnoozesAndSettings: false
    property bool driveRequestActive: false
    signal action(string name, var data)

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
                text: qsTr("Sync Across Computers")
            }

            SettingsCard {
                SettingsSwitchDelegate {
                    id: syncSwitch
                    Layout.fillWidth: true
                    text: qsTr("Sync snoozes and settings")
                    description: qsTr("Keeps snoozed conversations and Layang's settings the same on all your computers. They're saved in a hidden app folder in each account's Google Drive, which Layang can't use for anything else. Turning this on opens your browser so each account can allow it.")
                    checked: page.syncSnoozesAndSettings || page.driveRequestActive
                    onToggleRequested: next => page.action("setSetting", {
                        key: "syncSnoozesAndSettings",
                        value: next
                    })
                }
            }
        }
    }
}
