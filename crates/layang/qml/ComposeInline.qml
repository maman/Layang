// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import org.kde.kirigami as Kirigami

Rectangle {
    id: root

    property var draft
    signal submit(var draft, string mode, double when)
    signal saveDraft(var draft)
    signal discard()
    signal popOut(var draft)

    implicitWidth: 600
    implicitHeight: 430

    SystemPalette {
        id: sysPalette
        colorGroup: SystemPalette.Active
    }

    color: sysPalette.base
    radius: 6
    border.width: 1
    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.16)
    clip: true

    ComposeForm {
        id: form
        objectName: "composeForm"
        anchors.fill: parent
        inline: true
        draft: root.draft
        onSubmit: (draft, mode, when) => root.submit(draft, mode, when)
        onSaveDraft: draft => root.saveDraft(draft)
        onDiscard: root.discard()
        onPopOutRequested: draft => root.popOut(draft)
    }
}
