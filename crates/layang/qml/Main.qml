pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Addons

Kirigami.ApplicationWindow {
    id: window
    visible: true
    width: Math.min(1440, Screen.desktopAvailableWidth - 24)
    height: Math.min(900, Screen.desktopAvailableHeight - 56)
    minimumWidth: 320
    minimumHeight: 460
    font.pixelSize: 14
    title: syncStatus === "firstRun" ? "Layang" : folderTitle + " — Layang"
    wideScreen: width >= 1000
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.defaultColumnWidth: 20 * Kirigami.Units.gridUnit
    property string account: ""
    property string folderId: "INBOX"
    property var folders: []
    property string syncStatus: ""
    property string query: ""
    property bool searching: false
    property bool changing: false
    property double undoId: -1
    readonly property string viewId: query ? "~search:" + query : folderId
    readonly property string folderTitle: query ? qsTr("Search") : folders.find(f => f.id === folderId)?.name ?? qsTr("Inbox")
    readonly property color secondary: palette.base.hslLightness > 0.5 ? "#687989" : "#a8b9c6"
    readonly property bool reading: reader.thread >= 0
    readonly property var targets: threads.multi ? threads.selectedIds : reading ? [reader.thread] : []

    function setFolders(labels) {
        const icons = {
            "INBOX": "mail-folder-inbox", "~primary": "mail-folder-inbox", "~social": "system-users",
            "~promotions": "tag", "~updates": "view-refresh", "~forums": "dialog-messages",
            "STARRED": "rating-unrated", "~snoozed": "clock", "DRAFT": "document-edit",
            "SENT": "mail-send", "~all": "mail-folder-outbox", "SPAM": "mail-mark-junk", "TRASH": "edit-delete"
        }
        const colors = ["#4b87e9", "#15a768", "#f992b1", "#ffa83d", "#a881e1", "#ff5036"]
        let custom = 0
        for (const f of labels) {
            f.category = ["~primary", "~social", "~promotions", "~updates", "~forums"].includes(f.id)
            f.icon = icons[f.id] || ""
            f.heading = f.id === "STARRED" ? qsTr("Favorites") : !f.icon && !custom ? qsTr("Labels") : ""
            if (!f.icon)
                f.tint = colors[custom++ % colors.length]
        }
        folders = labels
    }
    function deselect() {
        threads.selectedIds = []
        reader.select(null)
    }
    function navigate(label) {
        if (sidebar.modal) sidebar.close()
        deselect()
        query = ""
        search.clear()
        searching = false
        folderId = label
        threads.reset(0, true)
        mailbox.folder(label)
        threads.forceActiveFocus()
    }
    function searchFor(text, remote) {
        if (!remote && text === query) return
        if (!text) {
            navigate(folderId)
            return
        }
        deselect()
        query = text
        threads.reset(0, true)
        mailbox.search(text, remote)
    }
    function activateSearch() {
        if (!wideScreen) deselect()
        searching = true
        search.forceActiveFocus()
        search.selectAll()
    }
    function change(action, data = {}) {
        if (!targets.length || changing) return
        changing = true
        mailbox.change(JSON.stringify(Object.assign({action, threads: targets}, data)))
    }
    function command(name, data = {}) {
        if (sidebar.modal) sidebar.close()
        switch (name) {
        case "search": activateSearch(); break
        case "about":
            about.active = true
            about.item.show()
            about.item.raise()
            about.item.requestActivate()
            break
        case "reauth": onboarding.open("reauth", {email: account}); break
        case "refresh": mailbox.refresh(); break
        case "labels": mailbox.selection_labels(JSON.stringify(targets)); break
        case "move": dialogs.open(name, {threads: targets, source: folderTitle}); break
        case "snooze": dialogs.open(name, {threads: targets}); break
        case "unsubscribe": dialogs.open(name, {sender: reader.latestMessage()?.from, email: account}); break
        case "archive": case "delete": case "read": case "unread": case "star": case "unstar": case "spam": case "notSpam":
            change(name); break
        default: window.showPassiveNotification(qsTr("This action is not available yet."))
        }
    }
    function undo() {
        if (undoId < 0) return
        mailbox.undo(undoId)
        undoId = -1
        undoTimer.stop()
    }
    Timer { id: undoTimer; interval: 8000; onTriggered: window.undoId = -1 }
    MailDialogs {
        id: dialogs
        folders: window.folders
        onAction: (name, data) => {
            switch (name) {
            case "labels":
                if (data.add.length || data.remove.length) window.change(name, data)
                break
            case "move": {
                const source = window.folders.find(f => !f.icon && f.id === window.viewId)
                window.change(name, {threads: data.threads, add: [data.labelId], remove: source ? [source.id] : []})
                break
            }
            case "snooze": window.change(name, data); break
            case "unsubscribe": window.showPassiveNotification(qsTr("One-click unsubscribe is not available yet. No request was sent.")); break
            default: window.showPassiveNotification(qsTr("This action is not available yet."))
            }
        }
    }
    Component.onCompleted: navigate("INBOX")
    Loader {
        id: about
        active: false
        sourceComponent: SettingsAboutWindow {
            transientParent: window
            width: Math.min(window.width, 820)
            height: Math.min(window.height, window.wideScreen ? 540 : 900)
            appIconSource: Qt.resolvedUrl("Layang16.svg")
            aboutData: ({
                copyrightStatement: "© 2026 Achmad Mahardi",
                licenses: layangLicenses,
                donateUrl: "https://github.com/sponsors/maman"
            })
        }
    }
    Onboarding {
        id: onboarding
        parent: window.contentItem
        anchors.fill: parent
        z: 100
        account: window.account
        onAction: (name, data) => {
            switch (name) {
            case "continueInBrowser": case "signInAgain": case "retryAuth": mailbox.signin(); break
            case "cancelAuth": mailbox.cancel_auth(); break
            case "menu": sidebar.openMenu(onboarding); break
            }
        }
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
                if (e.label === window.viewId) threads.reset(e.count, false)
                break
            case "page":
                if (e.label === window.viewId) {
                    threads.receive(e.offset, e.rows)
                    if (window.reading) reader.row = e.rows.find(row => row.thread === reader.thread) ?? reader.row
                }
                break
            case "selection":
                if (threads.multi) threads.selectedIds = e.threads
                break
            case "selectionLabels": {
                if (e.threads.length !== window.targets.length || e.threads.some((id, i) => id !== window.targets[i])) break
                const labels = {}
                for (const id in e.counts) labels[id] = e.counts[id] === e.threads.length ? "all" : "some"
                dialogs.open("labels", {threads: e.threads, labels})
                break
            }
            case "thread": reader.showThread(e); break
            case "body": case "bodyError": reader.showBody(e); break
            case "changed": {
                window.changing = false
                if (threads.multi || ["archive", "delete", "move", "snooze", "spam", "notSpam"].includes(e.action))
                    window.deselect()
                window.undoId = e.op
                undoTimer.restart()
                const notices = {archive: qsTr("Conversation archived"), delete: qsTr("Moved to Trash"), snooze: qsTr("Conversation snoozed"), read: qsTr("Marked as read"), unread: qsTr("Marked as unread")}
                window.showPassiveNotification(notices[e.action] ?? qsTr("Conversation updated"), 8000, qsTr("Undo"), window.undo)
                break
            }
            case "emptied":
                if (window.viewId === e.label) Qt.callLater(empty.celebrate)
                break
            case "undone": window.showPassiveNotification(qsTr("Change undone")); break
            case "status":
                window.syncStatus = e.state
                if (e.state === "firstRun") {
                    sidebar.drawerOpen = false
                    onboarding.open("firstRun")
                }
                if (e.state !== "downloading") progress.total = 0
                break
            case "progress":
                progress.total = e.total
                progress.done = e.done
                break
            case "browser":
                onboarding.open("waiting", {url: e.url})
                Qt.openUrlExternally(e.url)
                break
            case "authResult":
                if (e.state === "ready") {
                    onboarding.open("mail")
                    if (window.syncStatus === "firstRun") {
                        sidebar.drawerOpen = !sidebar.modal
                        window.navigate("INBOX")
                    }
                    window.syncStatus = "downloading"
                } else if (e.state === "denied") {
                    onboarding.open("denied")
                } else if (e.state !== "cancelled") {
                    onboarding.open("dismiss")
                    window.showPassiveNotification(e.state === "wrongAccount" ? qsTr("Sign in with the original Google account.")
                        : e.state === "storage" ? qsTr("Could not save the sign-in. Check your keyring and try again.")
                        : qsTr("Could not finish signing in. Try again."))
                }
                break
            case "error":
                window.changing = false
                window.showPassiveNotification(e.text)
                break
            }
        }
    }
    Kirigami.Action {
        id: newMessage
        text: qsTr("New Message")
        icon.name: "mail-message-new"
        shortcut: "Ctrl+N"
        onTriggered: window.command("compose")
    }
    Shortcut { sequence: "Ctrl+Q"; onActivated: Qt.quit() }
    Shortcut { sequence: "Ctrl+F"; onActivated: window.activateSearch() }
    Shortcut { sequence: "F5"; onActivated: mailbox.refresh() }
    Shortcut { sequence: "J"; enabled: !search.activeFocus; onActivated: threads.moveBy(1) }
    Shortcut { sequence: "K"; enabled: !search.activeFocus; onActivated: threads.moveBy(-1) }
    Shortcut { sequence: "E"; enabled: !search.activeFocus && (threads.multi || !!reader.row?.inbox); onActivated: window.change("archive") }
    Shortcut { sequence: "Delete"; enabled: !search.activeFocus && window.targets.length > 0; onActivated: window.change("delete") }
    Shortcut { sequence: "Ctrl+Z"; enabled: undoTimer.running && !search.activeFocus; onActivated: window.undo() }
    Shortcut {
        sequence: "Esc"
        enabled: !sidebar.modal || !sidebar.drawerOpen
        onActivated: {
            if (window.targets.length) window.deselect()
            else if (window.query || window.searching) window.navigate(window.folderId)
            threads.forceActiveFocus()
        }
    }
    globalDrawer: Sidebar {
        id: sidebar
        folders: window.folders
        folderId: window.folderId
        account: window.account
        needsAuth: window.syncStatus === "auth"
        compose: newMessage
        modal: !window.wideScreen
        onModalChanged: drawerOpen = !modal && window.syncStatus !== "firstRun"
        onNavigate: label => window.navigate(label)
        onCommand: (name, data) => window.command(name, data)
    }
    component Tool: QQC.ToolButton {
        display: QQC.AbstractButton.IconOnly
        QQC.ToolTip.text: text
        QQC.ToolTip.visible: hovered && display === QQC.AbstractButton.IconOnly
        QQC.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
    pageStack.initialPage: Kirigami.Page {
        id: page
        padding: 0
        background: Rectangle { color: window.palette.base }
        ColumnLayout {
            id: listPane
            visible: window.wideScreen || !window.reading
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            width: window.wideScreen ? window.pageStack.defaultColumnWidth : parent.width
            spacing: 0
            QQC.ToolBar {
                Layout.fillWidth: true
                Layout.preferredHeight: 46
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8; anchors.rightMargin: 8
                    spacing: 2
                    Tool { visible: !threads.multi && !sidebar.drawerOpen; text: qsTr("Show Sidebar"); icon.name: "application-menu"; onClicked: sidebar.open() }
                    QQC.CheckBox {
                        id: selectAll
                        visible: threads.multi
                        readonly property bool allSelected: threads.multi && threads.selectedIds.length === threads.count
                        checkState: allSelected ? Qt.Checked : Qt.PartiallyChecked
                        nextCheckState: () => checkState
                        Accessible.name: allSelected ? qsTr("Clear selection") : qsTr("Select all conversations")
                        onClicked: allSelected ? window.deselect() : mailbox.select_all()
                        indicator: Rectangle {
                            anchors.centerIn: parent
                            implicitWidth: 16; implicitHeight: 16; radius: 3
                            color: selectAll.palette.highlight
                            border.color: selectAll.visualFocus ? selectAll.palette.text : selectAll.palette.highlight
                            Rectangle {
                                visible: !selectAll.allSelected
                                anchors.centerIn: parent
                                width: 10; height: 2
                                color: selectAll.palette.highlightedText
                            }
                            Kirigami.Icon {
                                visible: selectAll.allSelected
                                anchors.fill: parent
                                source: "dialog-ok"
                                isMask: true
                                color: selectAll.palette.highlightedText
                            }
                        }
                    }
                    QQC.Label {
                        Layout.leftMargin: 4
                        Layout.fillWidth: true
                        text: threads.multi ? qsTr("%1 Selected").arg(threads.selectedIds.length) : window.folderTitle
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        font.pixelSize: threads.multi ? 15 : 18
                    }
                    Tool { visible: threads.multi; icon.name: "archive-insert"; text: qsTr("Archive"); onClicked: window.change("archive") }
                    Tool { visible: threads.multi; icon.name: "edit-delete"; text: qsTr("Delete"); onClicked: window.change("delete") }
                    Tool { visible: threads.multi; icon.name: "tag"; text: qsTr("Apply Labels…"); onClicked: window.command("labels") }
                    Tool { visible: threads.multi; icon.name: "mail-mark-read"; text: qsTr("Mark as Read"); onClicked: window.change("read") }
                    Tool { visible: !window.wideScreen && !threads.multi; icon.name: "search"; text: qsTr("Search"); onClicked: window.activateSearch() }
                    Tool {
                        visible: !threads.multi
                        icon.name: "view-filter"
                        text: qsTr("Filter")
                        display: window.wideScreen ? QQC.AbstractButton.TextBesideIcon : QQC.AbstractButton.IconOnly
                        onClicked: operators.open()
                    }
                    Tool {
                        visible: window.wideScreen || threads.multi
                        icon.name: "overflow-menu"
                        text: qsTr("More actions")
                        onClicked: listMenu.popup()
                        QQC.Menu {
                            id: listMenu
                            QQC.MenuItem { visible: !threads.multi; text: qsTr("Search mail"); onTriggered: window.activateSearch() }
                            QQC.MenuItem { visible: !threads.multi; text: qsTr("New Label…"); onTriggered: window.command("edit-label") }
                            QQC.MenuItem { visible: threads.multi; text: qsTr("Snooze…"); onTriggered: window.command("snooze") }
                            QQC.MenuItem { visible: threads.multi; text: qsTr("Move To…"); onTriggered: window.command("move") }
                            QQC.MenuItem { visible: threads.multi; text: qsTr("Mark as Unread"); onTriggered: window.change("unread") }
                        }
                    }
                }
            }
            Kirigami.SearchField {
                id: search
                Layout.fillWidth: true
                Layout.margins: 10
                visible: !threads.multi && (window.wideScreen || window.searching || !!window.query)
                placeholderText: qsTr("Search mail")
                onAccepted: window.searchFor(text.trim(), false)
                QQC.Label {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 8
                    text: "Ctrl+F"
                    visible: !search.text && !search.activeFocus
                    color: window.secondary
                    font.pixelSize: 12
                }
            }
            Kirigami.Separator { Layout.fillWidth: true; visible: search.visible }
            OnboardingProgress {
                id: progress
                Layout.fillWidth: true
                visible: total > 0
            }
            SyncBanner {
                Layout.fillWidth: true
                account: window.account
                problem: window.syncStatus
                onRetry: mailbox.refresh()
                onSignIn: window.command("reauth")
            }
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                ThreadList {
                    id: threads
                    anchors.fill: parent
                    folders: window.folders
                    secondary: window.secondary
                    selectedThread: reader.thread
                    onChosen: row => reader.select(row)
                    onToggleRequested: row => {
                        reader.select(null)
                        selectedIds = selectedIds.includes(row.thread) ? selectedIds.filter(id => id !== row.thread) : [...selectedIds, row.thread]
                    }
                }
                EmptyView {
                    id: empty
                    anchors.fill: parent
                    visible: threads.ready && !threads.count && window.syncStatus !== "downloading"
                    folderId: window.folderId
                    folderTitle: window.folderTitle
                    query: window.query
                    hasSnoozed: window.folders.some(f => f.id === "~snoozed" && f.total > 0)
                    onShowSnoozed: window.navigate("~snoozed")
                    onSearchGmail: window.searchFor(window.query, true)
                }
                Addons.FloatingButton {
                    visible: !window.wideScreen && !threads.multi
                    anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 16
                    action: newMessage
                }
            }
        }
        Kirigami.Separator { height: parent.height; x: listPane.width; visible: window.wideScreen }
        ColumnLayout {
            anchors.fill: parent
            anchors.leftMargin: window.wideScreen ? listPane.width + 1 : 0
            visible: window.wideScreen || window.reading
            spacing: 0
            QQC.ToolBar {
                Layout.fillWidth: true
                Layout.preferredHeight: 46
                RowLayout {
                    id: readerTools
                    readonly property bool expanded: window.wideScreen && width >= (reader.mailingList ? 720 : 610)
                    readonly property int buttonDisplay: expanded ? QQC.AbstractButton.TextBesideIcon : QQC.AbstractButton.IconOnly
                    component ReplyTool: Tool {
                        required property string operation
                        visible: window.wideScreen && reader.hasConversation && reader.messages.length > 0
                        display: readerTools.buttonDisplay
                        onClicked: reader.action(operation, {thread: reader.thread, id: reader.latestId()})
                    }
                    anchors.fill: parent
                    anchors.leftMargin: 6; anchors.rightMargin: 6
                    visible: window.reading
                    spacing: 2
                    Tool { visible: !window.wideScreen; icon.name: "go-previous"; text: qsTr("Back"); onClicked: window.deselect() }
                    ReplyTool { operation: "reply"; icon.name: "mail-reply-sender"; text: qsTr("Reply") }
                    ReplyTool { operation: "replyAll"; icon.name: "mail-reply-all"; text: qsTr("Reply All") }
                    ReplyTool { operation: "forward"; icon.name: "mail-forward"; text: qsTr("Forward") }
                    QQC.Label { Layout.fillWidth: true; text: window.wideScreen ? "" : reader.subject; textFormat: Text.PlainText; elide: Text.ElideRight }
                    QQC.ToolButton { visible: readerTools.expanded && reader.mailingList && !reader.spam; text: qsTr("Unsubscribe"); onClicked: window.command("unsubscribe") }
                    Tool { visible: !reader.spam; icon.name: "archive-insert"; text: qsTr("Archive"); enabled: !!reader.row?.inbox; display: readerTools.buttonDisplay; onClicked: window.change("archive") }
                    Tool { visible: reader.spam; icon.name: "mail-folder-inbox"; text: qsTr("Not Spam"); display: readerTools.buttonDisplay; onClicked: window.change("notSpam") }
                    Tool { icon.name: "edit-delete"; text: qsTr("Delete"); onClicked: window.change("delete") }
                    Tool { visible: readerTools.expanded && !reader.spam; icon.name: "clock"; text: qsTr("Snooze"); onClicked: window.command("snooze") }
                    Tool { visible: readerTools.expanded && !reader.spam; icon.name: "tag"; text: qsTr("Label"); onClicked: window.command("labels") }
                    Tool { visible: readerTools.expanded && !reader.spam; icon.name: "mail-mark-unread"; text: qsTr("Mark as Unread"); onClicked: window.change("unread") }
                    QQC.ToolSeparator { visible: window.wideScreen }
                    Tool {
                        icon.name: "overflow-menu"; text: qsTr("More actions")
                        onClicked: more.popup()
                        QQC.Menu {
                            id: more
                            QQC.MenuItem { visible: !readerTools.expanded && reader.mailingList && !reader.spam; text: qsTr("Unsubscribe"); onTriggered: window.command("unsubscribe") }
                            QQC.MenuItem { visible: !readerTools.expanded && !reader.spam; text: qsTr("Snooze…"); onTriggered: window.command("snooze") }
                            QQC.MenuItem { visible: !readerTools.expanded && !reader.spam; text: qsTr("Apply Labels…"); onTriggered: window.command("labels") }
                            QQC.MenuItem { text: qsTr("Mark as Unread"); onTriggered: window.change("unread") }
                            QQC.MenuItem { text: qsTr("Move To…"); onTriggered: window.command("move") }
                            QQC.MenuItem { visible: !reader.spam; text: qsTr("Report Spam"); onTriggered: window.change("spam") }
                        }
                    }
                }
            }
            Reader {
                id: reader
                Layout.fillWidth: true; Layout.fillHeight: true
                showReplyBar: !window.wideScreen
                visible: !threads.multi
                folders: window.folders
                secondary: window.secondary
                onAction: (name, data) => {
                    if (name === "findInAllMail") window.navigate("~all")
                    else if (name === "star") window.command("messageStar", data)
                    else window.command(name, data)
                }
            }
            Item {
                Layout.fillWidth: true; Layout.fillHeight: true
                visible: threads.multi
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - 40
                    icon.name: "mail-message"
                    text: threads.selectedIds.length === 1 ? qsTr("1 conversation selected") : qsTr("%1 conversations selected").arg(threads.selectedIds.length)
                    explanation: qsTr("Actions apply to all of them. Esc clears the selection.")
                    RowLayout {
                        Layout.alignment: Qt.AlignHCenter
                        QQC.Button { text: qsTr("Archive"); icon.name: "archive-insert"; onClicked: window.change("archive") }
                        QQC.Button { text: qsTr("Delete"); icon.name: "edit-delete"; onClicked: window.change("delete") }
                        QQC.Button { text: qsTr("Apply Labels…"); icon.name: "tag"; onClicked: window.command("labels") }
                        QQC.Button { text: qsTr("Mark as Read"); icon.name: "mail-mark-read"; onClicked: window.change("read") }
                    }
                }
            }
        }
    }
    Kirigami.SearchDialog {
        id: operators
        searchFieldPlaceholderText: qsTr("Search Gmail operators")
        model: ["from:", "subject:", "has:attachment", "is:unread", "is:starred", "in:inbox", "before:", "after:"].filter(op => op.includes(text.toLowerCase()))
        onAccepted: currentItem?.clicked()
        delegate: QQC.ItemDelegate {
            required property string modelData
            width: ListView.view.width
            text: modelData
            onClicked: {
                operators.close()
                window.activateSearch()
                search.text = (search.text.trim() + " " + modelData).trim()
                search.cursorPosition = search.text.length
            }
        }
    }
}
