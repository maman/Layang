// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

FormCard.FormCardDialog {
    id: root
    property var folders: []
    property bool createMode: false
    property string labelId: ""
    property string labelName: ""
    property string parentId: ""
    property color color: "#ffad47"
    property bool showInSidebar: true
    property bool showInList: true
    property var parentIds: []
    property var parentNames: []

    signal labelSaved(var data)

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)
    readonly property color frame: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)
    readonly property bool compact: width <= 460
    readonly property bool canSave: labelName.trim().length > 0
    readonly property var paletteColors: [
        "#fb4c2f", "#ffad47", "#fad165", "#16a766", "#43d692", "#4a86e8", "#a479e2", "#f691b3",
        "#f6c5be", "#ffe6c7", "#fef1d1", "#b9e4d0", "#c6f3de", "#c9daf8", "#e4d7f5", "#fcdee8",
        "#cc3a21", "#eaa041", "#f2c960", "#149e60", "#3dc789", "#3c78d8", "#8e63ce", "#e07798"
    ]

    function buildParentOptions(fullName) {
        const ids = [""]
        const names = [qsTr("None")]
        for (const folder of (folders || [])) {
            if (folder.icon)
                continue
            if (!createMode && String(folder.id) === labelId)
                continue
            if (!createMode && fullName.length > 0 && String(folder.name || "").startsWith(fullName + "/"))
                continue
            ids.push(String(folder.id))
            names.push(String(folder.name || ""))
        }
        parentIds = ids
        parentNames = names
    }

    // Gmail only stores palette colours; a tint from elsewhere selects the closest swatch.
    function nearestPaletteColor(value) {
        const target = Qt.color(value)
        let best = paletteColors[0]
        let distance = Infinity
        for (const swatch of paletteColors) {
            const c = Qt.color(swatch)
            const d = (c.r - target.r) ** 2 + (c.g - target.g) ** 2 + (c.b - target.b) ** 2
            if (d < distance) {
                distance = d
                best = swatch
            }
        }
        return best
    }

    function openWith(data) {
        data = data || {}
        createMode = data.create === true
        labelId = createMode ? "" : String(data.id ?? "")
        const fullName = String(data.name || "")
        let leaf = fullName
        let parentPath = ""
        if (!createMode) {
            const slash = fullName.lastIndexOf("/")
            if (slash >= 0) {
                parentPath = fullName.slice(0, slash)
                leaf = fullName.slice(slash + 1)
            }
        }
        labelName = leaf
        let pid = data.parentId !== undefined ? String(data.parentId) : ""
        if (!createMode && data.parentId === undefined && parentPath.length > 0) {
            const found = (folders || []).find(folder => !folder.icon && String(folder.name || "") === parentPath)
            if (found)
                pid = String(found.id)
        }
        parentId = pid
        color = nearestPaletteColor(String(data.tint || data.color || "#ffad47"))
        showInSidebar = data.showInSidebar !== undefined ? !!data.showInSidebar : true
        showInList = data.showInList !== undefined ? !!data.showInList : true
        buildParentOptions(fullName)
        title = createMode ? qsTr("Create Label") : qsTr("Edit Label")

        nameField.text = labelName
        parentCombo.currentIndex = Math.max(0, parentIds.indexOf(parentId))
        sidebarSwitch.checked = showInSidebar
        listSwitch.checked = showInList
        open()
        Qt.callLater(() => {
            nameField.forceActiveFocus()
            nameField.cursorPosition = nameField.text.length
        })
    }

    function selectColor(value) {
        color = String(value).toLowerCase()
    }

    function isSelectedColor(value) {
        return Qt.colorEqual(value, color)
    }

    function save() {
        if (!canSave)
            return
        const index = parentCombo.currentIndex
        const pid = index >= 0 && index < parentIds.length ? parentIds[index] : ""
        const pname = index >= 0 && index < parentNames.length ? parentNames[index] : ""
        labelSaved({
            create: createMode,
            id: labelId,
            name: labelName.trim(),
            parentId: pid,
            parentName: pid.length > 0 ? pname : "",
            color: String(color),
            showInSidebar: sidebarSwitch.checked,
            showInList: listSwitch.checked
        })
        close()
    }

    title: ""
    parent: typeof applicationWindow === "function" ? applicationWindow().overlay : undefined
    implicitWidth: Math.min(540, (parent ? parent.width : 540) - 24)
    width: implicitWidth
    margins: 12
    modal: true
    QQC.Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.42) }
    padding: 0
    standardButtons: QQC.Dialog.NoButton
    background: MailDialogsBackground {}
    header: MailDialogsHeader {
        dialog: root
        title: root.title
        showCloseButton: true
        separator: true
    }
    footer: QQC.Control {
        implicitHeight: 50
        padding: 0
        leftPadding: 12
        rightPadding: 12
        topPadding: 10
        bottomPadding: 10
        background: Rectangle {
            color: "transparent"
            Rectangle {
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: root.divider
            }
        }
        contentItem: RowLayout {
            spacing: 6
            Item { Layout.fillWidth: true }
            MailDialogsButton {
                text: qsTr("Save")
                primary: true
                enabled: root.canSave
                onClicked: root.save()
            }
            MailDialogsButton {
                text: qsTr("Cancel")
                onClicked: root.close()
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        color: palette.base
        implicitHeight: formColumn.implicitHeight

        ColumnLayout {
            id: formColumn
            width: parent.width
            spacing: 0

            MailDialogsFieldRow {
                Layout.fillWidth: true
                label: qsTr("Name")
                compact: root.compact
                QQC.TextField {
                    id: nameField
                    width: parent.width
                    height: 30
                    implicitHeight: 30
                    leftPadding: 8
                    rightPadding: 8
                    topPadding: 0
                    bottomPadding: 0
                    verticalAlignment: TextInput.AlignVCenter
                    placeholderText: qsTr("Label name")
                    font.pixelSize: 13
                    color: palette.windowText
                    placeholderTextColor: Kirigami.Theme.disabledTextColor
                    selectionColor: palette.highlight
                    selectedTextColor: palette.highlightedText
                    background: Rectangle {
                        radius: 5
                        color: palette.base
                        border.width: 1
                        border.color: nameField.activeFocus ? palette.highlight : root.frame
                        Rectangle {
                            visible: nameField.activeFocus
                            anchors.fill: parent
                            anchors.margins: 1
                            radius: 4
                            color: "transparent"
                            border.width: 1
                            border.color: palette.highlight
                        }
                    }
                    onTextEdited: root.labelName = text
                    onAccepted: root.save()
                }
            }

            Item {
                Layout.fillWidth: true
                implicitHeight: 1 + nestColumn.implicitHeight + 16
                Rectangle {
                    id: nestLine
                    anchors.top: parent.top
                    width: parent.width
                    height: 1
                    color: root.divider
                }
                ColumnLayout {
                    id: nestColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 18
                    anchors.rightMargin: 18
                    anchors.top: nestLine.bottom
                    anchors.topMargin: 8
                    spacing: 6
                    QQC.Label {
                        Layout.fillWidth: true
                        text: qsTr("Nest Under")
                        textFormat: Text.PlainText
                        lineHeight: 1.17
                        color: palette.windowText
                        font.pixelSize: 13
                    }
                    QQC.ComboBox {
                        id: parentCombo
                        Layout.fillWidth: true
                        Layout.preferredHeight: 30
                        implicitHeight: 30
                        font.pixelSize: 13
                        model: root.parentNames
                        background: Rectangle {
                            radius: 5
                            color: palette.button
                            border.width: 1
                            border.color: parentCombo.visualFocus || parentCombo.activeFocus ? palette.highlight : root.frame
                            Kirigami.Icon {
                                anchors.right: parent.right
                                anchors.rightMargin: 8
                                anchors.verticalCenter: parent.verticalCenter
                                source: "go-down"
                                color: palette.buttonText
                                implicitWidth: 16
                                implicitHeight: 16
                            }
                        }
                        contentItem: QQC.TextField {
                            text: parentCombo.displayText
                            readOnly: true
                            activeFocusOnTab: false
                            selectByMouse: false
                            cursorVisible: false
                            padding: 0
                            leftPadding: 8
                            rightPadding: 30
                            topPadding: 0
                            bottomPadding: 0
                            verticalAlignment: TextInput.AlignVCenter
                            font: parentCombo.font
                            color: palette.buttonText
                            background: null
                        }
                        onActivated: index => {
                            if (index >= 0 && index < root.parentIds.length)
                                root.parentId = root.parentIds[index]
                        }
                    }
                }
            }

            MailDialogsFieldRow {
                Layout.fillWidth: true
                label: qsTr("Color")
                compact: root.compact
                alignTop: true
                Item {
                    width: parent.width
                    height: implicitHeight
                    implicitHeight: swatchColumn.implicitHeight
                    ColumnLayout {
                        id: swatchColumn
                        width: parent.width
                        spacing: 0
                        GridLayout {
                            columns: 8
                            columnSpacing: 6
                            rowSpacing: 6
                            Repeater {
                                model: root.paletteColors
                                delegate: QQC.AbstractButton {
                                    id: swatch
                                    required property string modelData
                                    implicitWidth: 22
                                    implicitHeight: 22
                                    padding: 0
                                    hoverEnabled: true
                                    activeFocusOnTab: true
                                    Accessible.name: qsTr("Color %1").arg(swatch.modelData)
                                    onClicked: root.selectColor(swatch.modelData)
                                    background: Item {
                                        Rectangle {
                                            visible: root.isSelectedColor(swatch.modelData)
                                            anchors.fill: parent
                                            anchors.margins: -4
                                            radius: 7
                                            color: "transparent"
                                            border.width: 2
                                            border.color: palette.highlight
                                        }
                                        Rectangle {
                                            anchors.fill: parent
                                            radius: 4
                                            color: swatch.modelData
                                            border.width: 1
                                            border.color: Qt.rgba(0, 0, 0, 0.15)
                                            Rectangle {
                                                anchors.fill: parent
                                                radius: 3
                                                color: Qt.alpha(palette.windowText, swatch.hovered ? 0.08 : 0)
                                            }
                                            Kirigami.Icon {
                                                visible: root.isSelectedColor(swatch.modelData)
                                                anchors.centerIn: parent
                                                source: "checkmark-symbolic"
                                                color: "white"
                                                implicitWidth: 14
                                                implicitHeight: 14
                                            }
                                        }
                                    }
                                    contentItem: null
                                }
                            }
                        }
                        QQC.Label {
                            Layout.topMargin: 8
                            text: qsTr("Gmail only allows these colors.")
                            textFormat: Text.PlainText
                            lineHeight: 1.17
                            color: Kirigami.Theme.disabledTextColor
                            font.pixelSize: 12
                        }
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                implicitHeight: 12 + showLabel.implicitHeight + 6
                QQC.Label {
                    id: showLabel
                    x: 18
                    y: 12
                    width: parent.width - 36
                    text: qsTr("Show This Label")
                    textFormat: Text.PlainText
                    lineHeight: 1.17
                    color: Kirigami.Theme.disabledTextColor
                    font.bold: true
                    font.pixelSize: 13
                }
            }

            Item {
                Layout.fillWidth: true
                implicitHeight: 1 + sidebarColumn.implicitHeight + 16
                Rectangle {
                    id: sidebarLine
                    anchors.top: parent.top
                    width: parent.width
                    height: 1
                    color: root.divider
                }
                RowLayout {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: sidebarLine.bottom
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: 18
                    anchors.rightMargin: 18
                    anchors.topMargin: 8
                    anchors.bottomMargin: 8
                    spacing: 10
                    ColumnLayout {
                        id: sidebarColumn
                        Layout.fillWidth: true
                        spacing: 0
                        QQC.Label {
                            Layout.fillWidth: true
                            text: qsTr("In the sidebar")
                            textFormat: Text.PlainText
                            lineHeight: 1.17
                            color: palette.windowText
                            font.pixelSize: 13
                        }
                        QQC.Label {
                            Layout.fillWidth: true
                            text: qsTr("Hidden labels stay searchable")
                            textFormat: Text.PlainText
                            lineHeight: 1.17
                            color: Kirigami.Theme.disabledTextColor
                            font.pixelSize: 12
                        }
                    }
                    MailDialogsSwitch {
                        id: sidebarSwitch
                        Layout.alignment: Qt.AlignVCenter
                        Accessible.name: qsTr("In the sidebar")
                        onToggled: root.showInSidebar = checked
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                implicitHeight: 1 + listColumn.implicitHeight + 16
                Rectangle {
                    id: listLine
                    anchors.top: parent.top
                    width: parent.width
                    height: 1
                    color: root.divider
                }
                RowLayout {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: listLine.bottom
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: 18
                    anchors.rightMargin: 18
                    anchors.topMargin: 8
                    anchors.bottomMargin: 8
                    spacing: 10
                    ColumnLayout {
                        id: listColumn
                        Layout.fillWidth: true
                        spacing: 0
                        QQC.Label {
                            Layout.fillWidth: true
                            text: qsTr("On conversations in the list")
                            textFormat: Text.PlainText
                            lineHeight: 1.17
                            color: palette.windowText
                            font.pixelSize: 13
                        }
                    }
                    MailDialogsSwitch {
                        id: listSwitch
                        Layout.alignment: Qt.AlignVCenter
                        Accessible.name: qsTr("On conversations in the list")
                        onToggled: root.showInList = checked
                    }
                }
            }
        }
    }
}
