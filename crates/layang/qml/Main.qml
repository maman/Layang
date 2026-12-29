pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: window
    visible: true
    width: Math.min(1390, Screen.desktopAvailableWidth - 24)
    height: Math.min(830, Screen.desktopAvailableHeight - 56)
    minimumWidth: 950
    minimumHeight: 520
    font.pixelSize: 14
    title: folderTitle + " — Layang"
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    property string account: ""
    property string folderId: "INBOX"
    property var folders: []
    property string syncStatus: ""
    readonly property string folderTitle: folders.find(f => f.id === folderId)?.name ?? qsTr("Inbox")
    readonly property color divider: Qt.alpha(Kirigami.Theme.textColor, 0.18)
    readonly property color secondary: palette.base.hslLightness > 0.5 ? "#687989" : "#a8b9c6"
    readonly property int sidebarWidth: Math.round(Math.min(252, width * 0.18))
    readonly property int toolbarHeight: 46
    property double archiving: -1

    function setFolders(labels) {
        const icons = {
            "INBOX": "mail-folder-inbox", "~primary": "mail-folder-inbox",
            "STARRED": "rating-unrated", "~snoozed": "clock",
            "DRAFT": "document-edit", "SENT": "mail-send", "IMPORTANT": "mail-mark-important",
            "SPAM": "mail-mark-junk", "TRASH": "user-trash"
        }
        const colors = ["#4b87e9", "#15a768", "#f992b1", "#ffa83d", "#a881e1", "#ff5036"]
        let custom = 0
        for (const f of labels) {
            f.icon = icons[f.id] || ""
            f.heading = f.id === "STARRED" ? qsTr("Favorites") : !f.icon && !custom ? qsTr("Labels") : ""
            if (!f.icon)
                f.tint = colors[custom++ % colors.length]
        }
        folders = labels
    }

    function changeFolder(id) {
        if (id === folderId)
            return
        folderId = id
        reader.select(null)
        threads.reset(0, true)
        mailbox.folder(id)
    }

    Component.onCompleted: {
        mailbox.folder("INBOX")
        Qt.callLater(threads.forceActiveFocus)
    }

    Connections {
        target: mailbox
        function onUpdate(json) {
            const e = JSON.parse(json)
            switch (e.type) {
            case "folders":
                window.account = e.account
                window.setFolders(e.labels)
                break
            case "folder":
                if (e.label === window.folderId)
                    threads.reset(e.count, false)
                break
            case "page":
                if (e.label === window.folderId)
                    threads.receive(e.offset, e.rows)
                break
            case "thread":
                reader.showThread(e)
                break
            case "body":
            case "bodyError":
                reader.showBody(e)
                break
            case "archived":
                window.archiving = -1
                if (reader.thread === e.thread)
                    reader.select(null)
                toast.show(qsTr("Conversation archived"), e.op)
                break
            case "undone":
                toast.show(qsTr("Archive undone"), -1)
                break
            case "status":
                window.syncStatus = e.text
                break
            case "error":
                window.archiving = -1
                toast.show(e.text, -1)
                break
            }
        }
    }

    QQC.Action {
        id: refresh
        text: qsTr("Refresh")
        icon.name: "view-refresh"
        shortcut: "F5"
        onTriggered: mailbox.refresh()
    }
    QQC.Action {
        id: archive
        text: qsTr("Archive")
        icon.name: "archive-insert"
        shortcut: "E"
        enabled: !!reader.row?.inbox && window.archiving < 0
        onTriggered: {
            window.archiving = reader.thread
            mailbox.archive(reader.thread)
        }
    }
    Shortcut { sequence: "J"; onActivated: threads.moveBy(1) }
    Shortcut { sequence: "K"; onActivated: threads.moveBy(-1) }
    Shortcut { sequence: "Ctrl+Z"; enabled: toast.visible && toast.op >= 0; onActivated: toast.undo() }

    pageStack.initialPage: Kirigami.Page {
        id: page
        padding: 0
        background: Rectangle { color: window.palette.base }
        Rectangle {
            id: bar
            width: parent.width
            height: window.toolbarHeight
            color: Qt.tint(window.palette.window, Qt.alpha(Kirigami.Theme.textColor, 0.065))
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8
                Avatar { name: window.account; size: 28 }
                ColumnLayout {
                    Layout.preferredWidth: window.sidebarWidth - 68
                    Layout.fillWidth: false
                    spacing: 0
                    QQC.Label {
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        text: window.account
                        elide: Text.ElideMiddle
                        font.bold: true
                    }
                    QQC.Label {
                        text: qsTr("Gmail")
                        color: window.secondary
                        font.pixelSize: 12
                    }
                }
                QQC.Label {
                    Layout.preferredWidth: threads.width - refreshButton.width - 34
                    Layout.leftMargin: 24
                    textFormat: Text.PlainText
                    text: window.folderTitle
                    elide: Text.ElideRight
                    font.pixelSize: 18
                }
                QQC.ToolButton { id: refreshButton; action: refresh }
                Item { Layout.fillWidth: true }
                QQC.ToolButton { action: archive }
            }
            Rectangle { width: parent.width; height: 1; anchors.bottom: parent.bottom; color: window.divider }
        }
        Rectangle {
            id: sidebar
            width: window.sidebarWidth
            anchors.top: bar.bottom
            anchors.bottom: parent.bottom
            color: window.palette.window
            ListView {
                anchors.fill: parent
                anchors.topMargin: 8
                anchors.bottomMargin: status.height
                model: window.folders
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                QQC.ScrollBar.vertical: QQC.ScrollBar {}
                delegate: Column {
                    id: folder
                    required property var modelData
                    readonly property bool selected: window.folderId === modelData.id
                    width: sidebar.width
                    RowLayout {
                        visible: !!folder.modelData.heading
                        height: 39
                        width: parent.width
                        spacing: 8
                        QQC.Label {
                            Layout.leftMargin: 14
                            Layout.topMargin: 10
                            font.bold: true
                            font.pixelSize: 13
                            text: folder.modelData.heading
                        }
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.rightMargin: 14
                            Layout.topMargin: 10
                            implicitHeight: 1
                            color: window.divider
                        }
                    }
                    QQC.AbstractButton {
                        id: folderButton
                        width: parent.width - 12
                        x: 6
                        height: 30
                        hoverEnabled: true
                        Accessible.name: folder.modelData.name
                        onClicked: window.changeFolder(folder.modelData.id)
                        background: Rectangle {
                            anchors.fill: parent
                            anchors.margins: 1
                            radius: 4
                            color: Qt.alpha(Kirigami.Theme.highlightColor, folder.selected ? 0.22 : folderButton.hovered ? 0.1 : 0)
                            border.color: folder.selected || folderButton.visualFocus ? Kirigami.Theme.highlightColor : "transparent"
                        }
                        contentItem: RowLayout {
                            spacing: 8
                            Item {
                                Layout.leftMargin: folder.modelData.id === "~primary" ? 28 : 8
                                implicitWidth: 16
                                implicitHeight: 16
                                Kirigami.Icon {
                                    anchors.fill: parent
                                    source: folder.modelData.icon
                                    visible: !!source
                                }
                                Rectangle {
                                    anchors.centerIn: parent
                                    visible: !folder.modelData.icon
                                    width: 12
                                    height: 12
                                    radius: 3
                                    color: folder.modelData.tint ?? "transparent"
                                }
                            }
                            QQC.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: folder.modelData.name
                                elide: Text.ElideRight
                                maximumLineCount: 1
                                font.bold: folder.selected
                            }
                            QQC.Label {
                                Layout.rightMargin: 9
                                text: folder.modelData.unread || ""
                                font.bold: folder.selected
                                font.pixelSize: 12
                                color: folder.selected ? Kirigami.Theme.textColor : window.secondary
                            }
                        }
                    }
                }
            }
            QQC.Label {
                id: status
                anchors.bottom: parent.bottom
                width: parent.width
                height: 39
                leftPadding: 14
                rightPadding: 12
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
                font.pixelSize: 12
                textFormat: Text.PlainText
                text: window.syncStatus
                color: window.secondary
                Rectangle { width: parent.width; height: 1; color: window.divider }
            }
        }
        ThreadList {
            id: threads
            anchors.left: sidebar.right
            anchors.top: bar.bottom
            anchors.bottom: parent.bottom
            width: 360
            folders: window.folders
            secondary: window.secondary
            selectedThread: reader.thread
            onChosen: row => reader.select(row)
        }
        Reader {
            id: reader
            anchors.left: threads.right
            anchors.right: parent.right
            anchors.top: bar.bottom
            anchors.bottom: parent.bottom
            folders: window.folders
            secondary: window.secondary
        }
        Rectangle { x: sidebar.width; width: 1; height: parent.height; color: window.divider }
        Rectangle { x: sidebar.width + threads.width; width: 1; height: parent.height; color: window.divider }

        Rectangle {
            id: toast
            property double op: -1
            function show(message, operation) {
                notice.text = message
                op = operation
                timeout.restart()
            }
            function undo() {
                timeout.stop()
                mailbox.undo(op)
            }
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 22
            visible: timeout.running
            width: Math.min(parent.width - 48, contents.implicitWidth + 22)
            height: Math.max(40, contents.implicitHeight + 10)
            radius: 6
            color: "#292e32"
            Timer { id: timeout; interval: 8000 }
            RowLayout {
                id: contents
                anchors.centerIn: parent
                width: parent.width - 22
                spacing: 12
                QQC.Label {
                    id: notice
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: "white"
                }
                QQC.ToolButton {
                    visible: toast.op >= 0
                    text: qsTr("Undo")
                    font.bold: true
                    palette.buttonText: "#3daee9"
                    onClicked: toast.undo()
                }
            }
        }
    }
}
