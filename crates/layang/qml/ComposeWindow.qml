// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: window
    visible: true
    width: 660
    height: 580
    minimumWidth: 380
    minimumHeight: 420
    title: qsTr("New Message — Layang")
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    property var draft
    property alias editor: form
    property var accounts: []
    // The main window's sync state. Offline, drafts stay on this computer and Send
    // goes to the Outbox until the connection returns.
    property bool offline: false
    required property string localId
    signal submit(var draft, string mode, double when)
    signal saveDraft(var draft)
    signal discard(var snapshot)
    property int saving: 0
    property bool closeAfterSave: false
    property bool finished: false

    onClosing: event => {
        if (!finished) {
            form.flushSave()
            if (saving) {
                closeAfterSave = true
                event.accepted = false
                return
            }
        }
        destroy()
    }

    function acknowledge(mode, error) {
        if (mode === "save") --saving
        if (error) {
            closeAfterSave = false
            if (mode !== "save") {
                show()
                requestActivate()
            }
            showPassiveNotification(error)
        } else if (mode === "save") {
            form.savedAt = Date.now()
            if (closeAfterSave && !saving) close()
        } else {
            finished = true
            close()
        }
    }
    onOfflineChanged: if (form.ready) draft = Object.assign(form.snapshot(), {offline})
    Component.onCompleted: if (offline) draft = Object.assign({}, draft, {offline})

    // Send and Send and Archive hide the window and show "Sending…" with Undo in the
    // main window. A passive notification can't change its text, so there is no
    // countdown; it stays up for the undo-send delay the send was queued with.
    property var queued: null
    function queue(snapshot, mode, when) {
        if (mode === "schedule") {
            hide()
            submit(snapshot, mode, when)
            return
        }
        saveDraft(snapshot)
        queued = {snapshot, mode}
        undoWindow.interval = Math.max(1, Number(snapshot.undoSendSeconds) || 5) * 1000
        undoWindow.restart()
        hide()
        const host = transientParent as Kirigami.ApplicationWindow
        host?.showPassiveNotification(qsTr("Sending…"), undoWindow.interval, qsTr("Undo"), () => {
            if (!undoWindow.running)
                return
            undoWindow.stop()
            draft = queued.snapshot
            queued = null
            show()
            requestActivate()
        })
    }
    Timer {
        id: undoWindow
        onTriggered: {
            window.submit(window.queued.snapshot, window.queued.mode, 0)
            window.queued = null
        }
    }

    pageStack.initialPage: Kirigami.Page {
        padding: 0
        background: Rectangle { color: Kirigami.Theme.backgroundColor }
        ComposeForm {
            id: form
            objectName: "composeForm"
            anchors.fill: parent
            draft: window.draft
            accounts: window.accounts
            onSubmit: (draft, mode, when) => window.queue(draft, mode, when)
            onSaveDraft: draft => window.saveDraft(draft)
            onDiscard: window.discard(form.snapshot())
        }
    }
}
