// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

// Settings window contract:
// - Opens with the standard Window show() (also callable from C++/QML).
// - `account` is the active account context ("" for All Accounts).
// - Backend-owned properties below are read only by this view; changes emit
//   action(name, data) and wait for the backend to update the property.
// - No action reports success locally.
Kirigami.ApplicationWindow {
    id: settingsWindow

    property string account: ""
    signal action(string name, var data)

    // Backend state. Keep these bound to the real settings store in the app.
    property var accounts: []
    property var senders: []
    property int defaultSender: 0
    property var labels: []
    property bool notificationsEnabled: true
    property bool pushAvailable: false
    property bool instantNotifications: true
    property int undoSendSeconds: 5
    property bool syncSnoozesAndSettings: false
    property var driveRequest: null

    property string currentPage: "general"
    property bool narrowIndex: true
    property bool driveCancelRequested: false

    readonly property bool narrow: width < 640
    readonly property bool indexVisible: narrow && narrowIndex
    readonly property var pages: [
        { id: "general", title: qsTr("General"), icon: "configure" },
        { id: "accounts", title: qsTr("Accounts"), icon: "user" },
        { id: "composing", title: qsTr("Composing"), icon: "document-edit" },
        { id: "filters", title: qsTr("Filters"), icon: "view-filter" },
        { id: "signatures", title: qsTr("Signatures"), icon: "document-edit" },
        { id: "notifications", title: qsTr("Notifications"), icon: "notifications" },
        { id: "sync", title: qsTr("Storage and Sync"), icon: "folder-sync" }
    ]
    readonly property int pageIndex: {
        const index = pages.findIndex(entry => entry.id === currentPage)
        return index >= 0 ? index : 0
    }
    readonly property string pageTitle: pages[pageIndex].title
    readonly property bool driveRequestActive: !!driveRequest && driveRequest.active !== false && !driveCancelRequested

    function selectPage(id) {
        if (pages.some(entry => entry.id === id)) {
            currentPage = id
            narrowIndex = false
            Qt.callLater(() => rootPage.forceActiveFocus())
        }
    }

    function showPage(id) {
        selectPage(id)
    }

    function showRoot() {
        narrowIndex = true
        Qt.callLater(() => rootPage.forceActiveFocus())
    }

    onDriveRequestChanged: {
        driveCancelRequested = false
    }

    onDriveRequestActiveChanged: {
        if (driveRequestActive)
            driveDialog.open()
        else
            driveDialog.close()
    }

    onVisibleChanged: {
        if (visible && driveRequestActive && !driveDialog.opened)
            driveDialog.open()
        else if (!visible && driveDialog.opened)
            driveDialog.close()
        if (visible)
            Qt.callLater(() => rootPage.forceActiveFocus())
    }

    Shortcut {
        sequence: "Escape"
        enabled: settingsWindow.narrow && !settingsWindow.indexVisible && !driveDialog.opened
        onActivated: settingsWindow.showRoot()
    }

    visible: false
    width: 820
    height: 540
    minimumWidth: 360
    minimumHeight: 420
    title: qsTr("Settings — Layang")
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    pageStack.initialPage: Kirigami.Page {
        id: rootPage
        padding: 0
        background: Rectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
        }

        RowLayout {
            anchors.fill: parent
            spacing: 0

            Rectangle {
                id: sidebar
                visible: !settingsWindow.narrow
                Layout.preferredWidth: 210
                Layout.fillHeight: true
                color: settingsWindow.palette.window
                Kirigami.Theme.colorSet: Kirigami.Theme.Window
                Kirigami.Theme.inherit: false

                Rectangle {
                    anchors.right: parent.right
                    width: 1
                    height: parent.height
                    color: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
                }

                ColumnLayout {
                    anchors.fill: parent
                    anchors.topMargin: 6
                    spacing: 2

                    Repeater {
                        model: settingsWindow.pages

                        QQC2.AbstractButton {
                            id: navItem
                            required property var modelData
                            readonly property bool selected: settingsWindow.currentPage === modelData.id
                            Layout.preferredWidth: sidebar.width - 12
                            Layout.preferredHeight: 28
                            Layout.leftMargin: 6
                            Layout.rightMargin: 6
                            hoverEnabled: true
                            focusPolicy: Qt.StrongFocus
                            Accessible.name: modelData.title
                            onClicked: settingsWindow.selectPage(modelData.id)

                            background: Rectangle {
                                anchors.fill: parent
                                radius: 4
                                color: navItem.selected
                                    ? Qt.alpha(Kirigami.Theme.highlightColor, 0.24)
                                    : navItem.hovered ? Qt.alpha(Kirigami.Theme.highlightColor, 0.14)
                                    : navItem.visualFocus ? Qt.alpha(Kirigami.Theme.highlightColor, 0.1)
                                    : "transparent"
                                border.width: navItem.selected || navItem.visualFocus ? 1 : 0
                                border.color: Kirigami.Theme.highlightColor
                            }

                            contentItem: RowLayout {
                                spacing: 8

                                Kirigami.Icon {
                                    source: navItem.modelData.icon
                                    implicitWidth: 16
                                    implicitHeight: 16
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    text: navItem.modelData.title
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                    font.bold: navItem.selected
                                }
                            }
                        }
                    }

                    Item { Layout.fillHeight: true }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    Rectangle {
                        id: header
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
                                visible: settingsWindow.narrow && !settingsWindow.indexVisible
                                icon.name: "go-previous"
                                        display: QQC2.AbstractButton.IconOnly
                                text: qsTr("Back")
                                Accessible.name: qsTr("Back to settings")
                                flat: true
                                implicitWidth: 30
                                implicitHeight: 30
                                onClicked: settingsWindow.showRoot()
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                Layout.leftMargin: 6
                                textFormat: Text.PlainText
                                text: settingsWindow.indexVisible ? qsTr("Settings") : settingsWindow.pageTitle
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

                        // Narrow settings index: pages are chosen here, then the
                        // page header shows a back button.
                        QQC2.ScrollView {
                            id: indexView
                            visible: settingsWindow.indexVisible
                            anchors.fill: parent
                            clip: true
                            contentWidth: availableWidth
                            contentHeight: indexRoot.height
                            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                            Kirigami.Theme.colorSet: Kirigami.Theme.Window
                            Kirigami.Theme.inherit: false
                            background: Rectangle { color: Kirigami.Theme.backgroundColor }

                            Item {
                                id: indexRoot
                                width: indexView.availableWidth
                                height: indexColumn.implicitHeight + 4 + 14

                                ColumnLayout {
                                    id: indexColumn
                                    x: Math.round((parent.width - width) / 2)
                                    y: 14
                                    width: Math.min(parent.width - 20, 540)
                                    spacing: 0

                                    SettingsCard {
                                        Repeater {
                                            model: settingsWindow.pages

                                            ColumnLayout {
                                                id: indexRow
                                                required property var modelData
                                                required property int index
                                                Layout.fillWidth: true
                                                spacing: 0

                                                FormCard.AbstractFormDelegate {
                                                    Layout.fillWidth: true
                                                    onClicked: settingsWindow.selectPage(indexRow.modelData.id)

                                                    contentItem: RowLayout {
                                                        spacing: 12

                                                        Kirigami.Icon {
                                                            source: indexRow.modelData.icon
                                                            implicitWidth: 16
                                                            implicitHeight: 16
                                                        }

                                                        QQC2.Label {
                                                            Layout.fillWidth: true
                                                            textFormat: Text.PlainText
                                                            text: indexRow.modelData.title
                                                            elide: Text.ElideRight
                                                            maximumLineCount: 1
                                                        }

                                                        Kirigami.Icon {
                                                            source: "go-next"
                                                            color: Kirigami.Theme.disabledTextColor
                                                            implicitWidth: 16
                                                            implicitHeight: 16
                                                        }
                                                    }
                                                }

                                                FormCard.FormDelegateSeparator {
                                                    visible: indexRow.index < settingsWindow.pages.length - 1
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        StackLayout {
                            id: settingsPages
                            visible: !settingsWindow.indexVisible
                            anchors.fill: parent
                            currentIndex: settingsWindow.pageIndex

                            SettingsGeneralPage {
                                id: generalPage
                                narrow: settingsWindow.narrow
                                account: settingsWindow.account
                                onAction: (name, data) => settingsWindow.action(name, data)
                            }

                            SettingsAccountsPage {
                                id: accountsPage
                                narrow: settingsWindow.narrow
                                accounts: settingsWindow.accounts
                                onAction: (name, data) => settingsWindow.action(name, data)
                            }

                            SettingsComposingPage {
                                id: composingPage
                                narrow: settingsWindow.narrow
                                senders: settingsWindow.senders
                                defaultSender: settingsWindow.defaultSender
                                undoSendSeconds: settingsWindow.undoSendSeconds
                                onAction: (name, data) => settingsWindow.action(name, data)
                            }

                            SettingsFiltersPage {
                                id: filtersPage
                                narrow: settingsWindow.narrow
                                accounts: settingsWindow.accounts
                                onEditRequested: (owner, filter) => filterEditor.openFor(owner, filter)
                            }

                            SettingsSignaturesPage {
                                id: signaturesPage
                                narrow: settingsWindow.narrow
                                accounts: settingsWindow.accounts
                                onEditRequested: (owner, aliases, index) => {
                                    signatureEditor.account = owner.key
                                    signatureEditor.sendAs = aliases
                                    signatureEditor.currentSendAs = index
                                    signatureEditor.loadAlias(aliases[index].email)
                                    signatureEditor.open()
                                }
                            }

                            SettingsNotificationsPage {
                                id: notificationsPage
                                narrow: settingsWindow.narrow
                                notificationsEnabled: settingsWindow.notificationsEnabled
                                pushAvailable: settingsWindow.pushAvailable
                                instantNotifications: settingsWindow.instantNotifications
                                onAction: (name, data) => settingsWindow.action(name, data)
                            }

                            SettingsSyncPage {
                                id: syncPage
                                narrow: settingsWindow.narrow
                                syncSnoozesAndSettings: settingsWindow.syncSnoozesAndSettings
                                driveRequestActive: settingsWindow.driveRequestActive
                                onAction: (name, data) => settingsWindow.action(name, data)
                            }
                        }
                    }
                }
            }
        }
    }

    function reloadSettings() {
        filtersPage.reload()
        signaturesPage.reload()
    }

    FilterEditorDialog {
        id: filterEditor
        onAction: (name, data) => {
            if (name === "createFilter") {
                Mailbox.edit_setting(data.account, JSON.stringify(data))
                filterEditor.close()
            }
        }
    }

    SignatureEditorDialog {
        id: signatureEditor
        function loadAlias(email) {
            const entry = signaturesPage.signatures[account]?.[email]
            signatureHtml = entry?.html ?? ""
            savedToGmail = !!entry && !entry.pending
        }
        onAction: (name, data) => {
            if (name === "loadSignature") {
                signatureEditor.loadAlias(data.email)
                signatureEditor.loadDraft()
            } else if (name === "saveSignature") {
                Mailbox.edit_setting(signatureEditor.account, JSON.stringify({kind: "signature", email: data.email, html: data.html}))
                signatureEditor.close()
            }
        }
    }

    SettingsDriveDialog {
        id: driveDialog
        accountName: settingsWindow.driveRequest?.accountName ?? ""
        accountEmail: settingsWindow.driveRequest?.accountEmail ?? ""
        accountIndex: settingsWindow.driveRequest?.accountIndex ?? 1
        accountCount: settingsWindow.driveRequest?.accountCount ?? 1
        url: settingsWindow.driveRequest?.url ?? ""
        onCancelRequested: {
            settingsWindow.driveCancelRequested = true
            driveDialog.close()
            settingsWindow.action("cancelDriveSync", {
                account: accountEmail
            })
        }
    }
}
