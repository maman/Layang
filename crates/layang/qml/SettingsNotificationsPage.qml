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
    property bool notificationsEnabled: true
    property bool pushAvailable: false
    property bool instantNotifications: true
    signal action(string name, var data)

    function colorHex(value) {
        function part(number) {
            return ("0" + Math.round(Math.max(0, Math.min(1, number)) * 255).toString(16)).slice(-2)
        }
        return "#" + part(value.r) + part(value.g) + part(value.b)
    }

    readonly property string instantDescription: {
        if (!pushAvailable) {
            return "<b><font color=\"" + colorHex(Kirigami.Theme.textColor) + "\">"
                + qsTr("Needs a push service.") + "</font></b> "
                + qsTr("Install a UnifiedPush distributor, such as ntfy, and Layang uses it on its own. Until then Layang checks for new mail every minute.")
        }
        if (instantNotifications) {
            return qsTr("New mail arrives within seconds through your push service. Layang's relay uses your email address to route each alert, keeps only a scrambled form of it, and never receives your mail.")
        }
        return ""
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
                text: qsTr("New Mail")
            }

            SettingsCard {
                SettingsSwitchDelegate {
                    id: showNotificationsSwitch
                    Layout.fillWidth: true
                    text: qsTr("Show notifications")
                    description: qsTr("For accounts with categories, only mail in Primary.")
                    checked: page.notificationsEnabled
                    onToggleRequested: next => page.action("setSetting", {
                        key: "showNotifications",
                        value: next
                    })
                }

                FormCard.FormDelegateSeparator {}

                SettingsSwitchDelegate {
                    id: instantSwitch
                    Layout.fillWidth: true
                    text: qsTr("Instant notifications")
                    description: page.instantDescription
                    checked: page.pushAvailable && page.instantNotifications
                    enabled: page.pushAvailable
                    onToggleRequested: next => page.action("setSetting", {
                        key: "instantNotifications",
                        value: next
                    })
                }
            }
        }
    }
}
