// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang

// Mail action dialogs. `folders` is the sidebar list; entries with an empty
// `icon` are user labels {id, name, tint, icon}.
//
// open(name, data) / action(name, data):
//   "labels"       {threads, count?, query?, labels?: {id|name: "all"|"some"|"none"}}
//                  -> {threads, add: [labelId], remove: [labelId]}
//   "move"         {threads, count?, source?, query?}
//                  -> {threads, labelId, labelName}
//   "snooze"       {threads, now?, date?, hour?, minute?}   (now/date are epoch ms)
//                  -> {threads, wake}                      (epoch ms)
//   "edit-label"   {id, name, tint, ...} or {create: true, name, ...}
//                  -> {create, id, name, parentId, parentName, color, showInSidebar, showInList}
//   "delete-label" {id, name, count?, ...} -> echoed data + {id, name}
//   "unsubscribe"  {sender, email, account?, address?, thread?, count?, archive?, ...}
//                  -> echoed data + {archive}; without count, it counts the Inbox
//                  conversations from `address` other than `thread`
//   "filter"       {account, from?} or a Gmail filter resource {account, id, criteria, action}
//                  -> the editor's filterData()
// Create Label… in Apply Labels and Create Label “query” in Move open
// "edit-label" with {create: true, name}.
Item {
    id: root

    property var folders: []
    property var accounts: []
    property string promptAction: ""

    signal action(string name, var data)

    function open(name, data) {
        data = data || {}
        switch (name) {
        case "labels":
            labelsDialog.openWith(data)
            break
        case "move":
            moveDialog.openWith(data)
            break
        case "snooze":
            snoozeDialog.openWith(data)
            break
        case "edit-label":
            editLabelDialog.openWith(data)
            break
        case "delete-label":
            openDeleteLabel(data)
            break
        case "unsubscribe":
            openUnsubscribe(data)
            break
        case "filter":
            filterDialog.openFor(accounts.find(a => a.key === data.account) ?? accounts[0], data)
            break
        default:
            console.warn("MailDialogs: unknown dialog", name)
            break
        }
    }

    function openDeleteLabel(data) {
        const id = data.id !== undefined ? String(data.id) : ""
        const name = String(data.name || data.labelName || "")
        const count = Number(data.count ?? data.total ?? 0)
        let kept = qsTr("The conversations that have it are kept.")
        if (count === 1)
            kept = qsTr("The 1 conversation that has it is kept.")
        else if (count > 1)
            kept = qsTr("The %1 conversations that have it are kept.").arg(count)
        promptAction = "delete-label"
        promptDialog.openWith({
            heading: name.length > 0 ? qsTr("Delete the “%1” Label?").arg(name) : qsTr("Delete This Label?"),
            bodyText: qsTr("The label is removed from Gmail on all your devices, and Gmail can't bring it back."),
            boldText: kept,
            afterBoldText: qsTr(" They just lose this label."),
            checkboxText: "",
            confirmText: qsTr("Delete Label"),
            confirmIcon: "edit-delete",
            dialogWidth: 440,
            payload: Object.assign({}, data, { id: id, name: name })
        })
    }

    function openUnsubscribe(data) {
        const sender = String(data.sender || data.from || "")
        const email = String(data.email || data.accountEmail || "")
        const count = data.count !== undefined ? Number(data.count)
            : data.address ? GmailSettings.inbox_threads_from(data.account || 1, data.address, data.thread || 0) : 0
        const senderText = sender.length > 0 ? sender : qsTr("this sender")
        const emailText = email.length > 0 ? email : qsTr("your address")
        let archiveText = ""
        if (count === 1)
            archiveText = qsTr("Also archive 1 earlier conversation from %1").arg(senderText)
        else if (count > 1)
            archiveText = qsTr("Also archive the %1 earlier conversations from %2").arg(count).arg(senderText)
        promptAction = "unsubscribe"
        promptDialog.openWith({
            heading: sender.length > 0 ? qsTr("Unsubscribe from %1?").arg(sender) : qsTr("Unsubscribe?"),
            bodyText: qsTr("Layang asks %1 to stop sending to %2, using the one-click link in their messages. It can take a few days to stop.").arg(senderText).arg(emailText),
            boldText: "",
            afterBoldText: "",
            checkboxText: archiveText,
            checkboxChecked: data.archive !== undefined ? !!data.archive : true,
            confirmText: qsTr("Unsubscribe"),
            confirmIcon: "",
            dialogWidth: 460,
            payload: Object.assign({}, data)
        })
    }

    MailDialogsLabelChooser {
        id: labelsDialog
        folders: root.folders
        onLabelsApplied: (threads, add, remove) => root.action("labels", { threads: threads, add: add, remove: remove })
        onCreateLabelRequested: {
            labelsDialog.close()
            root.open("edit-label", { create: true, name: "" })
        }
    }

    MailDialogsMove {
        id: moveDialog
        folders: root.folders
        onMoved: target => root.action("move", {
            threads: moveDialog.threads.slice(),
            labelId: target.id,
            labelName: target.name
        })
        onCreateLabelRequested: name => {
            moveDialog.close()
            root.open("edit-label", { create: true, name: name })
        }
    }

    MailDialogsSnooze {
        id: snoozeDialog
        onSnoozed: (threads, wake) => root.action("snooze", {
            threads: threads.slice(),
            wake: wake
        })
    }

    MailDialogsEditLabel {
        id: editLabelDialog
        folders: root.folders
        onLabelSaved: data => root.action("edit-label", data)
    }

    FilterEditorDialog {
        id: filterDialog
        onAction: (name, data) => {
            if (name === "createFilter") {
                filterDialog.close()
                root.action("filter", data)
            }
        }
    }

    MailDialogsPrompt {
        id: promptDialog
        onConfirmed: data => root.action(root.promptAction, data)
    }
}
