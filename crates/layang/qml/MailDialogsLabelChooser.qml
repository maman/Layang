// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: root
    property var folders: []
    property var threads: []
    property int count: 0
    property string query: ""
    property var allItems: []
    property var initials: ({})
    property var states: ({})
    property var visibleItems: []

    signal labelsApplied(var threads, var add, var remove)
    signal createLabelRequested()

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)
    readonly property bool hasPartial: visibleItems.some(item => item.state === Qt.PartiallyChecked)
    readonly property string partialText: count === 1
        ? qsTr("This conversation has this label")
        : qsTr("Some of the %1 have this label").arg(count)

    function normalizeState(value) {
        if (value === true || value === "all" || value === "checked" || value === Qt.Checked)
            return Qt.Checked
        if (value === "some" || value === "partial" || value === "mixed" || value === Qt.PartiallyChecked)
            return Qt.PartiallyChecked
        return Qt.Unchecked
    }

    function openWith(data) {
        data = data || {}
        threads = Array.isArray(data.threads) ? data.threads.slice() : []
        count = data.threads ? threads.length : (data.count || 0)
        query = data.query || ""
        title = count === 1 ? qsTr("Apply Labels to 1 Conversation")
                            : qsTr("Apply Labels to %1 Conversations").arg(count)

        allItems = (folders || []).filter(folder => !folder.icon).map(folder => ({
            id: String(folder.id),
            name: folder.name || "",
            tint: folder.tint || "#4a86e8"
        }))
        initials = {}
        states = {}
        const marks = data.labels || {}
        for (const item of allItems) {
            let mark = marks[item.id]
            if (mark === undefined)
                mark = marks[item.name]
            const state = normalizeState(mark)
            initials[item.id] = state
            states[item.id] = state
        }
        search.text = query
        rebuild(true)
        open()
        Qt.callLater(() => {
            search.forceActiveFocus()
            list.currentIndex = list.count > 0 ? 0 : -1
        })
    }

    function rebuild(resetCurrent) {
        const needle = query.trim().toLowerCase()
        const items = []
        for (const item of allItems) {
            if (needle.length === 0 || item.name.toLowerCase().includes(needle)) {
                items.push({
                    id: item.id,
                    name: item.name,
                    tint: item.tint,
                    state: states[item.id] ?? Qt.Unchecked
                })
            }
        }
        visibleItems = items
        if (resetCurrent) {
            Qt.callLater(() => { list.currentIndex = list.count > 0 ? 0 : -1 })
        } else {
            const wanted = list.currentIndex
            Qt.callLater(() => {
                if (list.count === 0)
                    list.currentIndex = -1
                else
                    list.currentIndex = Math.max(0, Math.min(wanted, list.count - 1))
            })
        }
    }

    function toggle(id) {
        const current = states[id] ?? Qt.Unchecked
        let next
        if (current === Qt.PartiallyChecked)
            next = Qt.Checked
        else if (current === Qt.Checked)
            next = Qt.Unchecked
        else
            next = Qt.Checked
        states[id] = next
        rebuild(false)
    }

    function toggleCurrent() {
        if (list.currentIndex < 0 || list.currentIndex >= visibleItems.length)
            return
        toggle(visibleItems[list.currentIndex].id)
    }

    function apply() {
        const add = []
        const remove = []
        for (const item of allItems) {
            const initial = initials[item.id] ?? Qt.Unchecked
            const current = states[item.id] ?? initial
            if (current === Qt.Checked && initial !== Qt.Checked)
                add.push(item.id)
            else if (current === Qt.Unchecked && initial !== Qt.Unchecked)
                remove.push(item.id)
        }
        labelsApplied(threads, add, remove)
        close()
    }

    title: ""
    preferredWidth: 460
    maximumWidth: parent ? Math.max(0, parent.width - 24) : 460
    modal: true
    padding: 0
    QQC.Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.42) }
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round(72 + Kirigami.Units.gridUnit * 2 * (1 - opacity)) : 72
    background: MailDialogsBackground {}
    header: MailDialogsHeader {
        dialog: root
        title: root.title
        showCloseButton: true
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
            MailDialogsButton {
                text: qsTr("Create Label…")
                iconName: "list-add"
                onClicked: root.createLabelRequested()
            }
            Item { Layout.fillWidth: true }
            MailDialogsButton {
                text: qsTr("Apply")
                iconName: "tag"
                primary: true
                onClicked: root.apply()
            }
        }
    }

    ColumnLayout {
        spacing: 0
        implicitWidth: 460

        Item {
            Layout.fillWidth: true
            implicitHeight: 40
            Kirigami.SearchField {
                id: search
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                anchors.top: parent.top
                height: 30
                font.pixelSize: 13
                leftPadding: 30
                autoAccept: false
                placeholderText: qsTr("Search labels")
                background: Rectangle {
                    radius: 5
                    color: palette.base
                    border.width: 1
                    border.color: search.activeFocus ? palette.highlight : Qt.alpha(palette.windowText, root.dark ? 0.22 : 0.28)
                    Rectangle {
                        visible: search.activeFocus
                        anchors.fill: parent
                        anchors.margins: 1
                        radius: 4
                        color: "transparent"
                        border.width: 1
                        border.color: palette.highlight
                    }
                }
                onTextChanged: {
                    if (root.query !== text) {
                        root.query = text
                        root.rebuild(true)
                    }
                }
                onAccepted: {
                    if (list.activeFocus)
                        root.toggleCurrent()
                    else
                        root.apply()
                }
                Keys.onDownPressed: function(event) {
                    if (list.count > 0) {
                        if (list.currentIndex < 0)
                            list.currentIndex = 0
                        list.forceActiveFocus()
                    }
                    event.accepted = true
                }
                Keys.onUpPressed: function(event) {
                    if (list.count > 0) {
                        if (list.currentIndex < 0)
                            list.currentIndex = list.count - 1
                        list.forceActiveFocus()
                    }
                    event.accepted = true
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1 + listWrap.height
            color: palette.base
            Rectangle {
                id: topLine
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: root.divider
            }
            Item {
                id: listWrap
                anchors.top: topLine.bottom
                width: parent.width
                height: list.count > 0 ? Math.min(list.contentHeight, 6 * 34 + 8) : 64

                ListView {
                    id: list
                    anchors.fill: parent
                    visible: count > 0
                    clip: true
                    model: root.visibleItems
                    currentIndex: count > 0 ? 0 : -1
                    boundsBehavior: Flickable.StopAtBounds
                    reuseItems: false
                    activeFocusOnTab: true
                    header: Item { width: list.width; height: 4 }
                    footer: Item { width: list.width; height: 4 }
                    QQC.ScrollBar.vertical: QQC.ScrollBar {}
                    onCountChanged: {
                        if (count === 0)
                            currentIndex = -1
                        else if (currentIndex < 0 || currentIndex >= count)
                            currentIndex = 0
                    }
                    Keys.onUpPressed: function(event) {
                        if (currentIndex > 0)
                            currentIndex--
                        event.accepted = true
                    }
                    Keys.onDownPressed: function(event) {
                        if (currentIndex < count - 1)
                            currentIndex++
                        event.accepted = true
                    }
                    Keys.onReturnPressed: function(event) {
                        root.toggleCurrent()
                        event.accepted = true
                    }
                    Keys.onEnterPressed: function(event) {
                        root.toggleCurrent()
                        event.accepted = true
                    }
                    Keys.onSpacePressed: function(event) {
                        root.toggleCurrent()
                        event.accepted = true
                    }
                    delegate: QQC.CheckDelegate {
                        id: row
                        required property var modelData
                        required property int index
                        readonly property bool current: index === ListView.view.currentIndex

                        x: 6
                        width: ListView.view ? ListView.view.width - 12 : 400
                        height: 34
                        checkState: modelData.state
                        tristate: true
                        hoverEnabled: true
                        padding: 0
                        leftPadding: 36
                        rightPadding: 10
                        topPadding: 0
                        bottomPadding: 0
                        spacing: 10
                        activeFocusOnTab: false
                        Accessible.name: modelData.name

                        indicator: MailDialogsCheckIndicator {
                            x: 10
                            y: Math.round((row.height - height) / 2)
                            checkState: row.checkState
                        }
                        background: Rectangle {
                            anchors.fill: parent
                            anchors.topMargin: 1
                            anchors.bottomMargin: 1
                            radius: 4
                            color: row.current ? Qt.alpha(palette.highlight, 0.24)
                                 : row.hovered ? Qt.alpha(palette.highlight, 0.14)
                                 : "transparent"
                            border.width: row.current ? 1 : 0
                            border.color: palette.highlight
                        }
                        contentItem: RowLayout {
                            spacing: 10
                            Rectangle {
                                implicitWidth: 12
                                implicitHeight: 12
                                radius: 3
                                color: row.modelData.tint
                                Layout.alignment: Qt.AlignVCenter
                            }
                            QQC.Label {
                                Layout.fillWidth: true
                                text: row.modelData.name
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                maximumLineCount: 1
                                color: palette.text
                                font.pixelSize: 13
                            }
                        }
                        onClicked: root.toggle(row.modelData.id)
                    }
                }
                QQC.Label {
                    anchors.centerIn: parent
                    visible: list.count === 0
                    text: root.query.length > 0 ? qsTr("No matching labels") : qsTr("No labels")
                    color: Kirigami.Theme.disabledTextColor
                    font.pixelSize: 13
                }
            }
        }

        Rectangle {
            visible: root.hasPartial
            Layout.fillWidth: true
            implicitHeight: visible ? 34 : 0
            color: "transparent"
            Rectangle {
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: root.divider
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                spacing: 8
                MailDialogsCheckIndicator {
                    checkState: Qt.PartiallyChecked
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC.Label {
                    Layout.fillWidth: true
                    text: root.partialText
                    textFormat: Text.PlainText
                    color: Kirigami.Theme.disabledTextColor
                    font.pixelSize: 13
                    elide: Text.ElideRight
                    maximumLineCount: 1
                }
            }
        }
    }
}
