// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtCore
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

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
    property var accounts: []
    property int scope: 0
    readonly property var currentAccount: accounts.find(a => a.key === scope) ?? accounts[0]
    readonly property string account: currentAccount?.email ?? ""
    Settings {
        id: preferences
        category: "Composing"
        property string sender: ""
        property int undoSendSeconds: 5
    }
    readonly property var senders: {
        const result = []
        for (const a of accounts) {
            const primary = a.aliases.find(s => s.email === a.email) ?? {email: a.email, photoUrl: a.photoUrl}
            for (const s of [primary].concat(a.aliases.filter(s => s.email !== a.email))) {
                if (s.email.includes("@")) result.push(Object.assign({}, s, {
                    account: a.key, tint: a.tint, id: a.key + ":" + s.email
                }))
            }
        }
        return result
    }
    readonly property int defaultSender: Math.max(0, senders.findIndex(s => s.id === preferences.sender))
    property string folderId: "INBOX"
    readonly property var folders: currentAccount?.labels ?? []
    property bool firstRun: false
    property int authAccount: 0
    property var driveAccounts: []
    property int driveIndex: 0
    property var states: ({})
    readonly property string syncStatus: firstRun ? "firstRun" : states[currentAccount?.key] ?? ""
    property string query: ""
    property bool searching: false
    property bool changing: false
    property int nextComposer: 0
    property double undoId: -1
    property var undoReply: null
    readonly property string viewId: query ? "~search:" + query : folderId
    readonly property string folderTitle: query ? qsTr("Search") : folders.find(f => f.id === folderId)?.name ?? qsTr("Inbox")
    readonly property color secondary: palette.base.hslLightness > 0.5 ? "#687989" : "#a8b9c6"
    readonly property bool reading: reader.thread >= 0
    readonly property var targets: threads.multi ? threads.selectedIds : reading ? [reader.thread] : []

    function setFolders(directory) {
        const icons = {
            "IMPORTANT": "mail-mark-important", "INBOX": "mail-folder-inbox", "~primary": "mail-folder-inbox", "~social": "system-users",
            "~promotions": "tag", "~updates": "view-refresh", "~forums": "dialog-messages",
            "STARRED": "rating-unrated", "~snoozed": "clock", "DRAFT": "document-edit",
            "SENT": "mail-send", "~all": "mail-folder-outbox", "SPAM": "mail-mark-junk", "TRASH": "edit-delete"
        }
        const colors = ["#4b87e9", "#15a768", "#f992b1", "#ffa83d", "#a881e1", "#ff5036"]
        for (const a of directory) {
            a.tint = ["#3daee9", "#926ac5", "#27ae60", "#f67400"][(a.key - 1) % 4]
            let custom = 0
            for (const f of a.labels) {
                f.category = ["~primary", "~social", "~promotions", "~updates", "~forums"].includes(f.id)
                f.icon = icons[f.id] || ""
                if (!f.icon) f.tint = colors[custom++ % colors.length]
            }
        }
        accounts = directory
    }
    function deselect() {
        threads.selectedIds = []
        reader.select(null)
    }
    function navigate(label, key = scope) {
        if (sidebar.modal) sidebar.close()
        deselect()
        query = ""
        search.clear()
        searching = false
        scope = key
        folderId = label
        threads.reset(0, true)
        mailbox.folder(label, scope)
        threads.forceActiveFocus()
    }
    function searchFor(text) {
        suggestions.close()
        if (text === query) return
        if (!text) {
            navigate(folderId)
            return
        }
        deselect()
        query = text
        threads.reset(0, true)
        mailbox.search(text)
    }
    function filterSearch(accountKey) {
        const rows = (threads.pages[0] ?? []).filter(row => row.account === accountKey).slice(0, 3)
        dialogs.open("filter", {
            account: accountKey,
            criteria: JSON.parse(gmailSettings.filter_criteria(query)),
            searchQuery: query,
            searchRows: rows.map(row => ({from: row.participants, subject: row.subject, time: row.time}))
        })
    }
    function activateSearch() {
        if (sidebar.modal) sidebar.close()
        if (!wideScreen || threads.multi) deselect()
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
        case "palette": paletteDialog.open(); break
        case "compose": {
            const from = scope ? senders.find(s => s.account === scope) : senders[defaultSender]
            if (!from) {
                showPassiveNotification(qsTr("Waiting for the sending address."))
                break
            }
            const composer = composeWindow.createObject(window, {localId: Date.now() + ":" + (++nextComposer), draft: {from, fromChoices: senders,
                undoSendSeconds: preferences.undoSendSeconds}}) as Window
            composer.requestActivate()
            break
        }
        case "settings": case "accounts": {
            settings.active = true
            const panel = settings.item as SettingsWindow
            if (name === "accounts") panel.showPage(name)
            else if (panel.narrow) panel.showRoot()
            panel.show()
            panel.raise()
            panel.requestActivate()
            break
        }
        case "about": {
            about.active = true
            const panel = about.item as Window
            panel.show()
            panel.raise()
            panel.requestActivate()
            break
        }
        case "reauth": case "addAccount": case "removeAccount":
            authAccount = data.key ?? 0
            onboarding.open(name, {email: data.email, name: data.displayName})
            break
        case "refresh": mailbox.refresh(); break
        case "labels": case "move": mailbox.selection_labels(JSON.stringify(targets), name === "move"); break
        case "snooze": dialogs.open(name, {threads: targets}); break
        case "unsubscribe": {
            const message = reader.latestMessage()
            dialogs.open(name, {sender: message?.from, address: message?.email, account: reader.row?.account,
                thread: reader.thread, email: accounts.find(a => a.key === reader.row?.account)?.email ?? account})
            break
        }
        case "filterLike": dialogs.open("filter", {account: reader.row?.account, from: reader.latestMessage()?.email}); break
        case "edit-label": case "delete-label":
            dialogs.owner = data.key || (currentAccount?.key ?? 0)
            dialogs.open(name, data)
            break
        case "archive": case "delete": case "read": case "unread": case "star": case "unstar": case "spam": case "notSpam":
            change(name); break
        default: window.showPassiveNotification(qsTr("This action is not available yet."))
        }
    }
    function undo() {
        if (undoId < 0) return
        if (undoReply) mailbox.rsvp(undoReply.account, undoReply.id, "", undoId)
        else mailbox.undo(undoId)
        undoId = -1
        undoTimer.stop()
    }
    Timer { id: undoTimer; interval: 8000; onTriggered: window.undoId = -1 }
    MailDialogs {
        id: dialogs
        property int owner: 0
        folders: window.accounts.find(a => a.key === owner)?.labels ?? []
        accounts: window.accounts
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
            case "filter": mailbox.edit_setting(data.account, JSON.stringify(data)); break
            case "unsubscribe": window.showPassiveNotification(qsTr("One-click unsubscribe is not available yet. No request was sent.")); break
            default: window.showPassiveNotification(qsTr("This action is not available yet."))
            }
        }
    }
    Component.onCompleted: navigate("INBOX")
    Component {
        id: composeWindow
        ComposeWindow {
            id: composer
            transientParent: window
            accounts: window.accounts
            width: Math.min(660, window.width)
            height: window.wideScreen ? 580 : window.height
            offline: window.syncStatus === "offline"
            function write(snapshot, mode, when) {
                if (mode === "save") ++saving
                mailbox.compose(snapshot.from.account, localId, mode, when, JSON.stringify(snapshot))
            }
            onSaveDraft: snapshot => write(snapshot, "save", 0)
            onSubmit: (snapshot, mode, when) => write(snapshot, mode, when)
            onDiscard: snapshot => write(snapshot, "discard", 0)
            Connections {
                target: mailbox
                function onUpdate(json) {
                    const e = JSON.parse(json)
                    if (e.type === "compose" && e.key === composer.localId)
                        composer.acknowledge(e.mode, e.error)
                    if (e.type === "suggestions" && e.account) composer.editor.showSuggestions(e)
                }
            }
        }
    }
    Loader {
        id: settings
        active: false
        sourceComponent: SettingsWindow {
            id: settingsPanel
            transientParent: window
            width: Math.min(window.width, 820)
            height: Math.min(window.height, window.wideScreen ? 540 : 900)
            account: window.scope ? window.account : ""
            accounts: window.accounts
            senders: window.senders
            defaultSender: window.defaultSender
            undoSendSeconds: preferences.undoSendSeconds
            onAction: (name, data) => {
                if (name === "renameAccount") mailbox.rename_account(data.account, data.name)
                else if (name === "allowContacts") {
                    settingsPanel.hide()
                    window.requestActivate()
                    window.authAccount = data.key
                    mailbox.signin(data.key, false)
                }
                else if (name === "addAccount" || name === "removeAccount") {
                    settingsPanel.hide()
                    window.requestActivate()
                    window.command(name, data)
                }
                else if (name === "setSetting" && data.key === "sender") preferences.sender = data.value
                else if (name === "setSetting" && data.key === "undoSendSeconds") preferences.undoSendSeconds = data.value
                else if (name === "setSetting" && data.key === "syncSnoozesAndSettings" && data.value && window.accounts.length) {
                    window.driveAccounts = window.accounts.slice()
                    window.driveIndex = 0
                    mailbox.signin(window.driveAccounts[0].key, true)
                } else if (name === "cancelDriveSync") {
                    settings.item.driveRequest = null
                    mailbox.cancel_auth()
                }
                else showPassiveNotification(qsTr("This action is not available yet."))
            }
        }
    }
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
            case "continueInBrowser": case "signInAgain": case "retryAuth": mailbox.signin(window.authAccount, false); break
            case "removeAccount": mailbox.remove_account(window.authAccount); break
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
            case "settingChange": case "settingError": case "filtersUpdated": {
                if (settings.item) settings.item.reloadSettings()
                const host = settings.item?.visible ? settings.item : window
                if (e.type === "settingError") host.showPassiveNotification(qsTr("Couldn't save the change to Gmail."))
                else if (e.op) {
                    const notices = {create: qsTr("Filter saved"), edit: qsTr("Filter saved"),
                        delete: qsTr("Filter deleted"), signature: qsTr("Signature saved")}
                    host.showPassiveNotification(notices[e.kind], 8000, qsTr("Undo"),
                        () => mailbox.edit_setting(e.account, JSON.stringify({kind: "undo", op: e.op})))
                }
                break
            }
            case "folders":
                window.setFolders(e.accounts)
                break
            case "folder":
                if (e.label === window.viewId) {
                    empty.searchState = e.searchState ?? ""
                    threads.hasMore = e.more ?? false
                    threads.reset(e.count, false)
                }
                break
            case "suggestions":
                if (!e.account && search.activeFocus && search.text.trim() !== window.query && search.prefix === e.prefix && e.items.length) {
                    suggestions.items = e.items
                    suggestions.open()
                }
                break
            case "page":
                if (e.label === window.viewId) {
                    for (const row of e.rows) {
                        const owner = window.accounts.find(a => a.key === row.account)
                        const people = row.participants.match(/(?:"(?:[^"\\]|\\.)*"|[^,"]+)+/g) ?? []
                        row.participants = people.map(person => {
                            const parts = person.trim().match(/^(.*?)\s*<([^>]+)>$/)
                            const email = (parts?.[2] ?? person).trim().toLowerCase()
                            if (email === owner?.email.toLowerCase() || owner?.aliases.some(a => a.email.toLowerCase() === email))
                                return qsTr("me")
                            return parts ? parts[1].replace(/^"|"$/g, "") || parts[2] : person.trim()
                        }).join(", ")
                    }
                    threads.receive(e.offset, e.rows)
                    if (window.reading) reader.row = e.rows.find(row => row.thread === reader.thread) ?? reader.row
                }
                break
            case "selection":
                if (threads.multi) threads.selectedIds = e.threads
                break
            case "selectionLabels": {
                if (e.threads.length !== window.targets.length || e.threads.some((id, i) => id !== window.targets[i])) break
                dialogs.owner = e.account
                if (e.moving) {
                    dialogs.open("move", {threads: e.threads, source: window.folderTitle})
                    break
                }
                const labels = {}
                for (const id in e.counts) labels[id] = e.counts[id] === e.threads.length ? "all" : "some"
                dialogs.open("labels", {threads: e.threads, labels})
                break
            }
            case "thread": reader.showThread(e); break
            case "body": case "bodyError": reader.showBody(e); break
            case "refreshInvitation":
                if (reader.row?.account === e.account && reader.invitation)
                    mailbox.rsvp(e.account, reader.messageId, "", 0)
                break
            case "invitation":
                if (reader.row?.account === e.account && reader.messageId === e.id) reader.invitation = e.invitation
                if (e.op) {
                    window.undoReply = {account: e.account, id: e.id}
                    window.undoId = e.op
                    undoTimer.restart()
                    window.showPassiveNotification(qsTr("Response queued"), 8000, qsTr("Undo"), window.undo)
                } else if (e.undone) window.showPassiveNotification(qsTr("Response undone"))
                break
            case "changed": {
                window.undoReply = null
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
            case "removed":
                if (preferences.sender.startsWith(e.account + ":")) preferences.sender = ""
                window.authAccount = 0
                window.undoId = -1
                undoTimer.stop()
                window.navigate("INBOX", 0)
                break
            case "status":
                window.states = Object.assign({}, window.states, {[e.account]: e.state})
                if (e.state === "firstRun") {
                    window.firstRun = true
                    window.authAccount = 0
                    sidebar.drawerOpen = false
                    onboarding.open("firstRun")
                }
                if (e.state !== "downloading" && progress.owner === e.account) progress.total = 0
                break
            case "progress":
                progress.owner = e.account
                progress.total = e.total
                progress.done = e.done
                break
            case "browser":
                if (window.driveAccounts.length) {
                    const a = window.driveAccounts[window.driveIndex]
                    settings.item.driveRequest = {accountName: a.aliases[0]?.name || a.displayName, accountEmail: a.email,
                        accountIndex: window.driveIndex + 1, accountCount: window.driveAccounts.length, url: e.url}
                } else onboarding.open("waiting", {url: e.url})
                Qt.openUrlExternally(e.url)
                break
            case "authResult":
                if (window.driveAccounts.length) {
                    settings.item.driveRequest = null
                    if (e.state === "ready" && ++window.driveIndex < window.driveAccounts.length) {
                        mailbox.signin(window.driveAccounts[window.driveIndex].key, true)
                    } else {
                        window.driveAccounts = []
                        if (e.state !== "cancelled") settings.item.showPassiveNotification(e.state === "ready"
                            ? qsTr("Drive access granted. Sync is not available yet.") : qsTr("Drive access was not granted. Sync is off."))
                    }
                    break
                }
                if (e.state === "ready") {
                    onboarding.open("mail")
                    if (window.firstRun) {
                        window.firstRun = false
                        sidebar.drawerOpen = !sidebar.modal
                        window.navigate("INBOX", 0)
                    }
                    window.authAccount = 0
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
        text: qsTr("Compose")
        icon.name: "mail-message-new"
        shortcut: "Ctrl+N"
        onTriggered: window.command("compose")
    }
    Shortcut { sequence: "Ctrl+Q"; onActivated: Qt.quit() }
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
        accounts: window.accounts
        folderId: window.folderId
        scope: window.scope
        compose: newMessage
        modal: !window.wideScreen
        onModalChanged: drawerOpen = !modal && window.syncStatus !== "firstRun"
        onNavigate: (label, key) => window.navigate(label, key)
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
                    RowLayout {
                        Layout.leftMargin: 4
                        Layout.fillWidth: true
                        QQC.Label {
                            Layout.minimumWidth: 0
                            text: threads.multi ? qsTr("%1 Selected").arg(threads.selectedIds.length) : window.folderTitle
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font.pixelSize: threads.multi ? 15 : 18
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            visible: window.wideScreen && !threads.multi
                            text: "· " + (window.scope ? window.currentAccount?.displayName ?? "" : qsTr("All Accounts"))
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: window.secondary
                            font.pixelSize: 12
                        }
                        Item { visible: !window.wideScreen || threads.multi; Layout.fillWidth: true }
                    }
                    Tool { visible: threads.multi; icon.name: "archive-insert"; text: qsTr("Archive"); onClicked: window.change("archive") }
                    Tool { visible: threads.multi; icon.name: "edit-delete"; text: qsTr("Delete"); onClicked: window.change("delete") }
                    Tool { visible: threads.multi; icon.name: "tag"; text: qsTr("Apply Labels…"); onClicked: window.command("labels") }
                    Tool { visible: threads.multi; icon.name: "mail-mark-read"; text: qsTr("Mark as Read"); onClicked: window.change("read") }
                    Tool { visible: !window.wideScreen && !threads.multi; icon.name: "search"; text: qsTr("Search"); onClicked: window.activateSearch() }
                    Tool {
                        id: createFilter
                        visible: !threads.multi && !!window.query && search.text.trim() === window.query && window.accounts.length > 0
                        text: qsTr("Create Filter…")
                        display: QQC.AbstractButton.TextOnly
                        onClicked: {
                            if (!window.scope && window.accounts.length > 1) filterAccounts.open()
                            else window.filterSearch(window.currentAccount.key)
                        }
                        QQC.Menu {
                            id: filterAccounts
                            y: createFilter.height
                            Instantiator {
                                model: window.accounts
                                delegate: QQC.MenuItem {
                                    required property var modelData
                                    text: modelData.email
                                    onTriggered: window.filterSearch(modelData.key)
                                }
                                onObjectAdded: (index, item) => filterAccounts.insertItem(index, item)
                                onObjectRemoved: (index, item) => filterAccounts.removeItem(item)
                            }
                        }
                    }
                    Tool {
                        visible: !threads.multi
                        icon.name: "view-filter"
                        text: qsTr("Filter")
                        display: window.wideScreen && !createFilter.visible ? QQC.AbstractButton.TextBesideIcon : QQC.AbstractButton.IconOnly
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
                font.wordSpacing: chips.hasOperators ? 5 : 0
                SearchChips {
                    id: chips
                    field: search
                }
                readonly property string prefix: text.match(/(?:^|\s)(?:from|to):([^\s"]+)$/i)?.[1] ?? ""
                autoAccept: !prefix
                delaySearch: true
                onPrefixChanged: {
                    suggestions.close()
                    if (prefix && activeFocus) mailbox.suggest(prefix, 0)
                }
                onAccepted: window.searchFor(text.trim())
                QQC.Popup {
                    id: suggestions
                    property var items: []
                    y: search.height
                    width: search.width
                    padding: 4
                    contentItem: Column {
                        Repeater {
                            model: suggestions.items
                            QQC.ItemDelegate {
                                required property var modelData
                                width: parent.width
                                text: modelData.email
                                onClicked: {
                                    search.text = search.text.slice(0, -search.prefix.length) + modelData.email
                                    window.searchFor(search.text.trim())
                                }
                            }
                        }
                    }
                }
                QQC.Label {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 8
                    text: findShortcut
                    visible: !search.text
                    color: window.secondary
                    font.pixelSize: 12
                }
            }
            Kirigami.Separator { Layout.fillWidth: true; visible: search.visible }
            OnboardingProgress {
                id: progress
                property int owner: 0
                Layout.fillWidth: true
                visible: total > 0 && (!window.scope || window.scope === owner)
            }
            Repeater {
                model: window.accounts.filter((a, index, all) => {
                    if (window.scope) return a.key === window.scope
                    const state = window.states[a.key]
                    return state === "auth" || all.findIndex(other => window.states[other.key] === state) === index
                })
                SyncBanner {
                    required property var modelData
                    Layout.fillWidth: true
                    account: modelData.displayName
                    problem: window.states[modelData.key] ?? ""
                    onRetry: mailbox.refresh()
                    onSignIn: window.command("reauth", modelData)
                }
            }
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                ThreadList {
                    id: threads
                    anchors.fill: parent
                    footer: hasMore || (count && empty.searchState === "pending" && window.query) ? searchFooter : null
                    Component {
                        id: searchFooter
                        Item {
                            width: threads.width
                            height: Math.round(2.5 * Kirigami.Units.gridUnit)
                            RowLayout {
                                anchors.centerIn: parent
                                visible: empty.searchState === "pending"
                                spacing: Kirigami.Units.smallSpacing
                                QQC.BusyIndicator {
                                    Layout.preferredWidth: 16
                                    Layout.preferredHeight: 16
                                    running: visible
                                }
                                QQC.Label { text: qsTr("Searching Gmail…"); color: window.secondary }
                            }
                            QQC.Button {
                                id: moreButton
                                anchors.centerIn: parent
                                visible: empty.searchState !== "pending"
                                text: qsTr("Load More")
                                activeFocusOnTab: true
                                onActiveFocusChanged: if (activeFocus) threads.positionViewAtEnd()
                                Keys.onReturnPressed: click()
                                Keys.onEnterPressed: click()
                                onClicked: mailbox.load_more()
                            }
                        }
                    }
                    accounts: window.accounts
                    secondary: window.secondary
                    selectedThread: reader.thread
                    downloading: window.syncStatus === "downloading"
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
                    hasSnoozed: window.accounts.some(a => (!window.scope || a.key === window.scope)
                        && a.labels.some(f => f.id === "~snoozed" && f.total > 0))
                    onShowSnoozed: window.navigate("~snoozed")
                }
                QQC.RoundButton {
                    id: composeButton
                    visible: !window.wideScreen && !threads.multi
                    anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 16
                    action: newMessage
                    display: QQC.AbstractButton.IconOnly
                    width: 52; height: 52
                    highlighted: true
                    icon.color: palette.highlightedText
                    background: Rectangle { radius: width / 2; color: composeButton.down ? composeButton.palette.dark : composeButton.palette.highlight }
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
                    readonly property bool expanded: window.wideScreen && width >= 540
                    readonly property real remaining: width - reply.implicitWidth - replyAll.implicitWidth - forward.implicitWidth
                        - archive.implicitWidth - remove.implicitWidth - overflow.implicitWidth - separator.implicitWidth - 24
                    readonly property real extra: remaining - (unsubscribe.visible ? unsubscribe.implicitWidth : 0)
                    readonly property int buttonDisplay: expanded ? QQC.AbstractButton.TextBesideIcon : QQC.AbstractButton.IconOnly
                    component ReaderTool: Tool {
                        display: readerTools.buttonDisplay
                        implicitWidth: readerTools.expanded ? implicitBackgroundWidth - 10 : implicitHeight
                    }
                    component ReplyTool: ReaderTool {
                        required property string operation
                        visible: window.wideScreen && reader.hasConversation && reader.messages.length > 0
                        onClicked: reader.action(operation, {thread: reader.thread, id: reader.latestId()})
                    }
                    anchors.fill: parent
                    anchors.leftMargin: 6; anchors.rightMargin: 6
                    visible: window.reading
                    spacing: 2
                    Tool { visible: !window.wideScreen; icon.name: "go-previous"; text: qsTr("Back"); onClicked: window.deselect() }
                    ReplyTool { id: reply; operation: "reply"; icon.name: "mail-reply-sender"; text: qsTr("Reply") }
                    ReplyTool { id: replyAll; operation: "replyAll"; icon.name: "mail-reply-all"; text: qsTr("Reply All") }
                    ReplyTool { id: forward; operation: "forward"; icon.name: "mail-forward"; text: qsTr("Forward") }
                    QQC.Label { Layout.fillWidth: true; text: window.wideScreen ? "" : reader.subject; textFormat: Text.PlainText; elide: Text.ElideRight }
                    QQC.ToolButton { id: unsubscribe; visible: readerTools.expanded && reader.mailingList && !reader.spam && readerTools.remaining >= implicitWidth; text: qsTr("Unsubscribe"); onClicked: window.command("unsubscribe") }
                    ReaderTool { id: archive; visible: reader.hasConversation && !reader.spam; icon.name: "archive-insert"; text: qsTr("Archive"); enabled: !!reader.row?.inbox; onClicked: window.change("archive") }
                    ReaderTool { visible: reader.spam; icon.name: "mail-folder-inbox"; text: qsTr("Not Spam"); onClicked: window.change("notSpam") }
                    ReaderTool { id: remove; visible: reader.hasConversation; icon.name: "edit-delete"; text: qsTr("Delete"); onClicked: window.change("delete") }
                    ReaderTool { id: snooze; visible: readerTools.expanded && reader.hasConversation && !reader.spam && readerTools.extra >= implicitWidth; icon.name: "clock"; text: qsTr("Snooze"); onClicked: window.command("snooze") }
                    ReaderTool { id: label; visible: snooze.visible && readerTools.extra >= snooze.implicitWidth + implicitWidth; icon.name: "tag"; text: qsTr("Label"); onClicked: window.command("labels") }
                    ReaderTool { id: unread; visible: label.visible && readerTools.extra >= snooze.implicitWidth + label.implicitWidth + implicitWidth; icon.name: "mail-mark-unread"; text: qsTr("Mark as Unread"); onClicked: window.change("unread") }
                    QQC.ToolSeparator { id: separator; visible: window.wideScreen && reader.hasConversation }
                    Tool {
                        id: overflow
                        visible: reader.hasConversation
                        icon.name: "overflow-menu"; text: qsTr("More actions")
                        onClicked: more.popup()
                        QQC.Menu {
                            id: more
                            QQC.MenuItem { visible: !unsubscribe.visible && reader.mailingList && !reader.spam; text: qsTr("Unsubscribe"); onTriggered: window.command("unsubscribe") }
                            QQC.MenuItem { visible: !snooze.visible && !reader.spam; text: qsTr("Snooze…"); onTriggered: window.command("snooze") }
                            QQC.MenuItem { visible: !label.visible && !reader.spam; text: qsTr("Apply Labels…"); onTriggered: window.command("labels") }
                            QQC.MenuItem { visible: !unread.visible; text: qsTr("Mark as Unread"); onTriggered: window.change("unread") }
                            QQC.MenuItem { text: qsTr("Move To…"); onTriggered: window.command("move") }
                            QQC.MenuItem { visible: !reader.spam; text: qsTr("Report Spam"); onTriggered: window.change("spam") }
                            QQC.MenuItem { text: qsTr("Filter Messages Like These…"); onTriggered: window.command("filterLike") }
                        }
                    }
                }
            }
            Reader {
                id: reader
                offline: window.states[row?.account] === "offline"
                Layout.fillWidth: true; Layout.fillHeight: true
                showReplyBar: !window.wideScreen
                visible: !threads.multi
                folders: window.accounts.find(a => a.key === reader.row?.account)?.labels ?? window.folders
                secondary: window.secondary
                onAction: (name, data) => {
                    if (name === "findInAllMail") window.navigate("~all")
                    else if (name === "rsvp") mailbox.rsvp(reader.row.account, reader.messageId, data.answer, 0)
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
        id: paletteDialog
        searchFieldPlaceholderText: qsTr("Search actions")
        model: [
            { title: qsTr("Find"), key: findShortcut, command: "search" },
            { title: qsTr("Compose"), key: "Ctrl+N", command: "compose" },
            { title: qsTr("Refresh"), key: "F5", command: "refresh" },
            { title: qsTr("Manage Accounts…"), key: "", command: "accounts" },
            { title: qsTr("Configure Layang…"), key: "Ctrl+Shift+,", command: "settings" }
        ].filter(a => a.title.toLowerCase().includes(text.toLowerCase()))
        onAccepted: (currentItem as QQC.ItemDelegate)?.clicked()
        delegate: QQC.ItemDelegate {
            required property var modelData
            width: ListView.view.width
            text: modelData.title
            QQC.Label { anchors.right: parent.right; anchors.rightMargin: 12; anchors.verticalCenter: parent.verticalCenter; text: parent.modelData.key; color: window.secondary }
            onClicked: {
                paletteDialog.close()
                Qt.callLater(window.command, modelData.command)
            }
        }
    }
    Kirigami.SearchDialog {
        id: operators
        searchFieldPlaceholderText: qsTr("Search Gmail operators")
        model: ["from:", "subject:", "has:attachment", "is:unread", "is:starred", "in:inbox", "before:", "after:"].filter(op => op.includes(text.toLowerCase()))
        onAccepted: (currentItem as QQC.ItemDelegate)?.clicked()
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
