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
    signal submit(var draft, string mode, double when)
    signal saveDraft(var draft)
    signal discard()

    pageStack.initialPage: Kirigami.Page {
        padding: 0
        background: Rectangle { color: Kirigami.Theme.backgroundColor }
        ComposeForm {
            id: form
            objectName: "composeForm"
            anchors.fill: parent
            draft: window.draft
            accounts: window.accounts
            onSubmit: (draft, mode, when) => window.submit(draft, mode, when)
            onSaveDraft: draft => window.saveDraft(draft)
            onDiscard: window.discard()
        }
    }
}
