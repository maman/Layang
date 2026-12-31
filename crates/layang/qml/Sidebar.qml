// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtCore
import QtQuick.Controls as QQC
import QtQuick.Controls.impl as ControlsImpl
import QtQuick.Layouts
import QtQuick.Templates as T
import org.kde.kirigami as Kirigami

Kirigami.GlobalDrawer {
    id: drawer
    required property var accounts
    required property string folderId
    required property int scope
    required property QQC.Action compose
    signal navigate(string label, int key)
    signal command(string name, var data)
    Settings {
        id: prefs
        category: "Sidebar"
        property list<string> expanded: ["INBOX"]
    }
    function toggle(group, keyboard) {
        const open = Array.from(prefs.expanded)
        prefs.expanded = open.includes(group) ? open.filter(k => k !== group) : open.concat(group)
        // Rebuilding the rows replaces the focused delegate as well.
        list.forceLayout()
        const item = list.itemAtIndex(rows.findIndex(row => row.group === group)) as SidebarRow
        item?.disclosure.forceActiveFocus(keyboard ? Qt.TabFocusReason : Qt.MouseFocusReason)
    }
    readonly property var rows: {
        const result = []
        if (!accounts.length) return result
        const expanded = Array.from(prefs.expanded)
        for (const f of accounts[0].labels) {
            if (!f.icon || f.category || f.id === "IMPORTANT") continue
            const open = expanded.includes(f.id)
            const children = accounts.map(a => Object.assign({}, a.labels.find(l => l.id === f.id), {key: a.key,
                name: a.displayName, icon: "", bar: accounts.length > 1 ? a.tint : null, child: true}))
            result.push(Object.assign({}, f, {key: 0, group: f.id, open, heading: f.id === "INBOX" ? qsTr("Favorites") : "",
                unread: open ? 0 : children.reduce((sum, l) => sum + l.unread, 0),
                total: open ? 0 : children.reduce((sum, l) => sum + l.total, 0)}))
            if (open) for (const child of children) result.push(child)
        }
        for (const a of accounts) {
            result.push(Object.assign({}, a.labels.find(f => f.id === "IMPORTANT"), {key: a.key, heading: a.displayName, tint: accounts.length > 1 ? a.tint : null}))
            for (const category of [true, false]) {
                const group = a.key + (category ? ":categories" : ":more")
                const open = expanded.includes(group)
                result.push({group, open, icon: category ? "view-grid" : "folder",
                    name: category ? qsTr("Categories") : qsTr("More")})
                if (open) {
                    for (const f of a.labels) {
                        if (category ? f.category : !f.icon) result.push(Object.assign({}, f, {key: a.key, child: true}))
                    }
                }
            }
        }
        return result
    }
    function openMenu(anchor) {
        mainMenu.parent = anchor
        mainMenu.x = 6
        mainMenu.y = 44
        mainMenu.open()
    }
    width: 252
    handleVisible: false
    handle.visible: false
    // Older Kirigami drawers set each edge explicitly, overriding padding.
    leftPadding: 0
    topPadding: 0
    rightPadding: 0
    bottomPadding: 0
    contentItem: ColumnLayout {
        spacing: 0
        QQC.ToolBar {
            Layout.fillWidth: true
            Layout.preferredHeight: 46
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                spacing: 8
                Image { Layout.leftMargin: 4; source: "Layang16.svg"; sourceSize: Qt.size(22, 22) }
                QQC.Label { Layout.fillWidth: true; text: "Layang"; font.bold: true; font.pixelSize: 15 }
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
            model: drawer.rows
            boundsBehavior: Flickable.StopAtBounds
            QQC.ScrollBar.vertical: QQC.ScrollBar {}
            delegate: SidebarRow {}
            component SidebarRow: Column {
                id: item
                required property var modelData
                property alias disclosure: arrow
                width: list.width
                RowLayout {
                    visible: !!item.modelData.heading
                    height: 32
                    width: parent.width
                    Rectangle { Layout.leftMargin: 14; visible: !!item.modelData.tint; implicitWidth: 3; implicitHeight: 12; radius: 1.5; color: item.modelData.tint ?? "transparent" }
                    QQC.Label { Layout.leftMargin: item.modelData.tint ? 0 : 14; Layout.maximumWidth: 188; elide: Text.ElideMiddle; textFormat: Text.PlainText; text: item.modelData.heading ?? ""; font.bold: true; font.pixelSize: 13 }
                    Kirigami.Separator { Layout.fillWidth: true; Layout.rightMargin: 14 }
                }
                QQC.ItemDelegate {
                    id: button
                    x: 6
                    width: item.width - 12
                    height: 30
                    verticalPadding: 0
                    leftPadding: item.modelData.child ? 40 : 24
                    rightPadding: list.contentHeight > list.height ? 20 : 8
                    highlighted: drawer.scope === item.modelData.key && drawer.folderId === item.modelData.id
                    Accessible.name: item.modelData.name
                    onClicked: item.modelData.id ? drawer.navigate(item.modelData.id, item.modelData.key) : drawer.toggle(item.modelData.group, visualFocus)
                    Keys.onLeftPressed: event => {
                        event.accepted = arrow.visible
                        if (arrow.visible && item.modelData.open) drawer.toggle(item.modelData.group, true)
                    }
                    Keys.onRightPressed: event => {
                        event.accepted = arrow.visible
                        if (arrow.visible && !item.modelData.open) drawer.toggle(item.modelData.group, true)
                    }
                    T.AbstractButton {
                        id: arrow
                        visible: !!item.modelData.group
                        hoverEnabled: true
                        width: button.leftPadding
                        height: button.height
                        anchors.verticalCenter: button.verticalCenter
                        ControlsImpl.IconImage {
                            anchors.centerIn: parent
                            width: 12; height: 12
                            name: item.modelData.open ? "go-down" : "go-next"
                            readonly property bool active: arrow.hovered || arrow.down || arrow.visualFocus
                            color: active && !button.highlighted ? Kirigami.Theme.highlightColor : rowLabel.color
                            opacity: active ? 1 : 0.55
                        }
                        Accessible.name: (item.modelData.open ? qsTr("Collapse %1") : qsTr("Expand %1")).arg(item.modelData.name)
                        onClicked: drawer.toggle(item.modelData.group, visualFocus)
                    }
                    background: Rectangle {
                        anchors.fill: parent
                        anchors.margins: 1
                        radius: 4
                        color: Qt.alpha(button.palette.active.highlight, button.highlighted ? 0.22 : button.hovered && !arrow.hovered ? 0.1 : 0)
                        border.color: button.highlighted || button.visualFocus ? button.palette.active.highlight : "transparent"
                    }
                    contentItem: RowLayout {
                        spacing: 8
                        Item {
                            implicitWidth: 16; implicitHeight: 16
                            ControlsImpl.IconImage { anchors.fill: parent; color: drawer.palette.windowText; name: item.modelData.icon ?? ""; visible: !item.modelData.bar && !!name }
                            Rectangle { anchors.centerIn: parent; visible: !!item.modelData.bar; width: 3; height: 14; radius: 1.5; color: item.modelData.bar ?? "transparent" }
                            Rectangle { anchors.centerIn: parent; visible: !item.modelData.icon && !!item.modelData.tint; width: 12; height: 12; radius: 2; color: item.modelData.tint ?? "transparent" }
                        }
                        QQC.Label {
                            id: rowLabel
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
                            text: ["SENT", "~all", "TRASH"].includes(item.modelData.id) ? "" :
                                (["~snoozed", "DRAFT", "STARRED"].includes(item.modelData.id) ? item.modelData.total : item.modelData.unread) || ""
                            color: drawer.palette.windowText
                            font.pixelSize: 12
                            font.bold: ["INBOX", "SPAM", "IMPORTANT", "~primary"].includes(item.modelData.id) || !item.modelData.icon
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
