// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Templates as T
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

// A FormCard-style switch row. It stays controlled by `checked`: user input
// emits toggleRequested(nextChecked) and the switch waits for the backend to
// update `checked`, so a failed or slow save never looks successful.
T.SwitchDelegate {
    id: root

    property string description: ""
    property bool _syncing: false
    signal toggleRequested(bool nextChecked)

    checkable: false
    horizontalPadding: 14
    verticalPadding: 10

    implicitWidth: contentItem.implicitWidth + leftPadding + rightPadding
    implicitHeight: contentItem.implicitHeight + topPadding + bottomPadding

    Layout.fillWidth: true
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    background: FormCard.FormDelegateBackground {
        control: root
    }

    Accessible.description: root.description
    Accessible.role: Accessible.CheckBox
    Accessible.onPressAction: root.toggleRequested(!root.checked)
    Accessible.onToggleAction: root.toggleRequested(!root.checked)

    onClicked: root.toggleRequested(!root.checked)

    contentItem: RowLayout {
        spacing: 14

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            QQC2.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: root.text
                elide: Text.ElideRight
                wrapMode: Text.Wrap
                maximumLineCount: 2
                color: root.enabled ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                Accessible.ignored: true
            }

            QQC2.Label {
                Layout.fillWidth: true
                visible: root.description !== ""
                text: root.description
                wrapMode: Text.Wrap
                // A disabled row fades only its title and switch; the description keeps the card's dim colour.
                color: root.parent?.Kirigami.Theme.disabledTextColor ?? Kirigami.Theme.disabledTextColor
                font.pixelSize: 12
                Accessible.ignored: true
            }
        }

        QQC2.Switch {
            id: switchItem
            focusPolicy: Qt.NoFocus
            Layout.alignment: Qt.AlignVCenter

            enabled: root.enabled
            checked: root.checked

            spacing: 0
            contentItem: null
            topPadding: 0
            leftPadding: 0
            rightPadding: 0
            bottomPadding: 0

            onToggled: {
                if (root._syncing)
                    return
                const next = checked
                root._syncing = true
                checked = Qt.binding(() => root.checked)
                root._syncing = false
                root.toggleRequested(next)
            }

            Accessible.ignored: true
        }
    }
}
