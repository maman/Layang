// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as Kirigami

Kirigami.InlineMessage {
    id: banner
    required property string problem
    required property string account
    signal retry()
    signal signIn()
    position: Kirigami.InlineMessage.Position.Header
    readonly property bool locked: problem === "keyring" || problem === "portal"
    visible: locked || ["offline", "quota", "auth"].includes(problem)
    type: problem === "portal" ? Kirigami.MessageType.Error
        : locked || problem === "auth" ? Kirigami.MessageType.Warning : Kirigami.MessageType.Information
    icon.name: locked ? "lock" : problem === "auth" ? "dialog-warning" : problem === "quota" ? "info-symbolic" : "view-refresh"
    // The mockup tints the lock and the info glyph in the message's own colour.
    icon.color: problem === "portal" ? Kirigami.Theme.negativeTextColor : problem === "keyring" ? Kirigami.Theme.neutralTextColor
        : problem === "quota" ? Kirigami.Theme.activeTextColor : "transparent"
    text: {
        switch (problem) {
        case "offline": return qsTr("You're offline. Changes are saved here and sync when you're back online.")
        case "quota": return qsTr("Gmail is limiting how often Layang can sync. New mail may arrive a few minutes late; everything else works.")
        case "keyring": return qsTr("Layang couldn't open your keyring, so new mail and sending are paused.")
        case "portal": return qsTr("Layang needs a keyring app such as KWallet or GNOME Keyring to check your mail.")
        case "auth": return qsTr("The %1 account needs you to sign in again. New mail for it is paused.").arg(account)
        default: return ""
        }
    }
    // Reserve the action column even while InlineMessage reflows during a resize.
    rightPadding: (problem === "quota" ? 0 : button.implicitWidth) + Kirigami.Units.largeSpacing
    QQC.Button {
        id: button
        anchors.right: parent.right
        anchors.rightMargin: Kirigami.Units.smallSpacing
        anchors.verticalCenter: parent.verticalCenter
        visible: banner.problem !== "quota"
        text: banner.problem === "auth" ? qsTr("Sign In") : banner.locked ? qsTr("Retry") : qsTr("Retry Now")
        onClicked: banner.problem === "auth" ? banner.signIn() : banner.retry()
    }
}
