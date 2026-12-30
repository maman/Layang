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
    property var accounts: []
    // The main window's sync state. Offline, drafts stay on this computer and Send
    // goes to the Outbox until the connection returns.
    property bool offline: false
    // The engine has no draft or send calls yet. saveDraft and submit are where they
    // plug in; until then nothing leaves this computer. submit fires only after the
    // undo-send delay has passed without Undo.
    signal submit(var draft, string mode, double when)
    signal saveDraft(var draft)
    signal discard()

    // Mock acknowledgement until the engine stores drafts: report the save as done,
    // on this computer while offline.
    function acknowledge(snapshot) {
        draft = Object.assign(snapshot, {offline, savedAt: Date.now()})
    }
    onOfflineChanged: if (form.ready) draft = Object.assign(form.snapshot(), {offline})
    Component.onCompleted: if (offline) draft = Object.assign({}, draft, {offline})

    // Send and Send and Archive hide the window and show "Sending…" with Undo in the
    // main window. A passive notification can't change its text, so there is no
    // countdown; it stays up for the undo-send delay the send was queued with.
    property var queued: null
    function queue(snapshot, mode, when) {
        if (mode === "schedule") {
            submit(snapshot, mode, when)
            close()
            return
        }
        queued = {snapshot, mode}
        undoWindow.interval = Math.max(1, Number(snapshot.undoSendSeconds) || 5) * 1000
        undoWindow.restart()
        hide()
        transientParent?.showPassiveNotification(qsTr("Sending…"), undoWindow.interval, qsTr("Undo"), () => {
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
            window.close()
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
            onSaveDraft: draft => {
                window.saveDraft(draft)
                window.acknowledge(draft)
            }
            onDiscard: window.discard()
        }
    }
}
