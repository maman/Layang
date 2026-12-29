pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.GlobalDrawer {
    id: drawer
    required property var folders
    required property string folderId
    required property string account
    required property bool needsAuth
    required property QQC.Action compose
    signal navigate(string label)
    signal command(string name, var data)
    function openMenu(anchor) {
        mainMenu.parent = anchor
        mainMenu.x = 6
        mainMenu.y = 44
        mainMenu.open()
    }
    width: 252
    handleVisible: false
    padding: 0
    contentItem: ColumnLayout {
        spacing: 0
        QQC.ToolBar {
            Layout.fillWidth: true
            Layout.preferredHeight: 46
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                QQC.ToolButton {
                    id: switcher
                    Layout.fillWidth: true
                    Accessible.name: qsTr("Switch account")
                    onClicked: accounts.open()
                    contentItem: RowLayout {
                        spacing: 8
                        Avatar { name: drawer.account; size: 26 }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            QQC.Label {
                                Layout.fillWidth: true
                                text: drawer.account
                                textFormat: Text.PlainText
                                font.bold: true
                                elide: Text.ElideMiddle
                            }
                            QQC.Label { text: qsTr("Gmail"); font.pixelSize: 12; opacity: 0.75 }
                        }
                        Kirigami.Icon { source: "go-down"; implicitWidth: 16; implicitHeight: 16 }
                    }
                    QQC.Menu {
                        id: accounts
                        y: switcher.height
                        width: Math.min(360, drawer.parent.width - 16)
                        QQC.MenuItem { text: qsTr("All Accounts"); icon.name: "group"; onTriggered: drawer.navigate("INBOX") }
                        QQC.MenuSeparator {}
                        QQC.MenuItem {
                            text: drawer.account
                            icon.name: drawer.needsAuth ? "dialog-warning" : "user-identity"
                            onTriggered: drawer.navigate("INBOX")
                        }
                        QQC.MenuSeparator {}
                        QQC.MenuItem { text: qsTr("Add Account…"); icon.name: "list-add"; onTriggered: drawer.command("add", {}) }
                        QQC.MenuItem { text: qsTr("Manage Accounts…"); icon.name: "configure"; onTriggered: drawer.command("accounts", {}) }
                    }
                }
                QQC.ToolButton {
                    id: menuButton
                    icon.name: "application-menu"
                    Accessible.name: qsTr("Main menu")
                    down: pressed || mainMenu.visible
                    onClicked: {
                        mainMenu.parent = menuButton
                        mainMenu.x = 0
                        mainMenu.y = height
                        mainMenu.open()
                    }
                    QQC.Menu {
                        id: mainMenu
                        y: menuButton.height
                        width: Math.min(Math.max(360, implicitWidth), parent.Window.width - 16)
                        QQC.MenuItem { action: QQC.Action { text: qsTr("Configure Layang…"); icon.name: "configure"; shortcut: "Ctrl+Shift+,"; onTriggered: drawer.command("settings", {}) } }
                        QQC.MenuItem { action: QQC.Action { text: qsTr("Configure Keyboard Shortcuts…"); icon.name: "configure-shortcuts"; shortcut: "Ctrl+Alt+,"; onTriggered: drawer.command("shortcuts", {}) } }
                        QQC.MenuItem { action: QQC.Action { text: qsTr("Command Palette"); icon.name: "search"; shortcut: "Ctrl+Alt+I"; onTriggered: drawer.command("palette", {}) } }
                        QQC.MenuSeparator {}
                        QQC.MenuItem { text: qsTr("Manage Accounts…"); icon.name: "user-identity"; onTriggered: drawer.command("accounts", {}) }
                        QQC.MenuItem { text: qsTr("Show Sidebar"); checkable: true; checked: drawer.drawerOpen; onTriggered: drawer.close() }
                        QQC.MenuSeparator {}
                        QQC.MenuItem { text: qsTr("Report Bug…"); icon.name: "tools-report-bug"; onTriggered: Qt.openUrlExternally("https://github.com/maman/Layang/issues/new") }
                        QQC.MenuSeparator {}
                        QQC.MenuItem { text: qsTr("About Layang"); icon.source: Qt.resolvedUrl("Layang16.svg"); onTriggered: drawer.command("about", {}) }
                        QQC.MenuItem { text: qsTr("About KDE"); icon.name: "kde"; onTriggered: drawer.command("kde", {}) }
                    }
                }
            }
        }
        QQC.Button {
            Layout.fillWidth: true
            Layout.margins: 10
            Layout.bottomMargin: 4
            action: drawer.compose
        }
        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: drawer.folders
            boundsBehavior: Flickable.StopAtBounds
            QQC.ScrollBar.vertical: QQC.ScrollBar {}
            delegate: Column {
                id: item
                required property var modelData
                width: list.width
                RowLayout {
                    visible: !!item.modelData.heading
                    height: 32
                    width: parent.width
                    QQC.Label { Layout.leftMargin: 14; text: item.modelData.heading; font.bold: true; font.pixelSize: 13 }
                    Kirigami.Separator { Layout.fillWidth: true; Layout.rightMargin: 14 }
                }
                QQC.ItemDelegate {
                    id: button
                    x: 6
                    width: item.width - 12
                    height: 30
                    verticalPadding: 0
                    leftPadding: item.modelData.category ? 28 : 8
                    highlighted: drawer.folderId === item.modelData.id
                    Accessible.name: item.modelData.name
                    onClicked: drawer.navigate(item.modelData.id)
                    background: Rectangle {
                        anchors.fill: parent
                        anchors.margins: 1
                        radius: 4
                        color: Qt.alpha(button.palette.active.highlight, button.highlighted ? 0.22 : button.hovered ? 0.1 : 0)
                        border.color: button.highlighted || button.visualFocus ? button.palette.active.highlight : "transparent"
                    }
                    contentItem: RowLayout {
                        spacing: 8
                        Item {
                            implicitWidth: 16; implicitHeight: 16
                            Kirigami.Icon { anchors.fill: parent; source: item.modelData.icon; visible: !!source }
                            Rectangle { anchors.centerIn: parent; visible: !item.modelData.icon; width: 12; height: 12; radius: 2; color: item.modelData.tint ?? "transparent" }
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: 4
                            textFormat: Text.PlainText
                            text: item.modelData.name
                            font.bold: button.highlighted
                            color: drawer.palette.windowText
                            elide: Text.ElideRight
                        }
                        QQC.Label {
                            Layout.topMargin: 3
                            text: (["~snoozed", "DRAFT"].includes(item.modelData.id) ? item.modelData.total : item.modelData.unread) || ""
                            color: drawer.palette.windowText
                            font.pixelSize: 12
                            font.bold: !!item.modelData.unread
                        }
                    }
                    TapHandler {
                        acceptedButtons: Qt.RightButton
                        enabled: !item.modelData.icon
                        onTapped: labelMenu.popup()
                    }
                    QQC.Menu {
                        id: labelMenu
                        QQC.MenuItem { text: qsTr("Edit Label…"); onTriggered: drawer.command("edit-label", item.modelData) }
                        QQC.MenuItem { text: qsTr("Delete Label…"); onTriggered: drawer.command("delete-label", item.modelData) }
                    }
                }
            }
        }
        Kirigami.Separator { Layout.fillWidth: true }
        QQC.ItemDelegate {
            Layout.fillWidth: true
            Layout.preferredHeight: 38
            icon.name: "configure"
            text: qsTr("Settings")
            onClicked: drawer.command("settings", {})
        }
    }
}
