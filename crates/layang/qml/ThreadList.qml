// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import Layang
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ListView {
    id: list
    required property var accounts
    required property color secondary
    required property double selectedThread
    property var selectedIds: []
    readonly property bool multi: selectedIds.length > 0
    signal chosen(var row)
    signal toggleRequested(var row)
    readonly property int rowHeight: Math.round(5.5 * Kirigami.Units.gridUnit)
    property var pages: ({})
    property int pendingIndex: -1
    property int cursor: -1
    property bool ready: false
    // The first download has no rows yet: draw the mockup's shorter placeholders under the progress header.
    property bool downloading: false
    property bool hasMore: false

    function reset(total, changedFolder) {
        const previous = contentY - originY
        pages = {}
        pendingIndex = -1
        ready = !changedFolder
        model = total
        if (changedFolder) {
            hasMore = false
            cursor = -1
            positionViewAtBeginning()
        } else if (previous > 0 && count) {
            contentY = originY + Math.max(0, Math.min(previous, count * rowHeight + (footerItem?.height ?? 0) - height))
        }
        Qt.callLater(requestVisible)
    }

    // Null marks an outstanding request. Keep only the viewport and its adjacent pages.
    function requestVisible() {
        if (!count)
            return
        const first = Math.max(0, Math.min(count - 1, Math.floor((contentY - originY) / rowHeight)))
        const start = Math.floor(first / 64) * 64
        const end = Math.min(count, first + Math.ceil(height / rowHeight) + 1)
        for (const offset in pages) {
            if (Number(offset) < start - 64 || Number(offset) >= end + 64)
                delete pages[offset]
        }
        for (let offset = start; offset < end; offset += 64) {
            if (pages[offset] === undefined) {
                pages[offset] = null
                Mailbox.page(offset)
            }
        }
    }

    function receive(offset, rows) {
        if (pages[offset] !== null)
            return
        pages[offset] = rows
        pagesChanged()
        for (let i = 0; i < rows.length; ++i) {
            if (rows[i].thread === selectedThread)
                cursor = offset + i
        }
        if (pendingIndex >= offset && pendingIndex < offset + rows.length)
            choose(pendingIndex)
    }

    function rowAt(i) {
        const page = pages[i - i % 64]
        return page ? page[i % 64] : null
    }

    function choose(i) {
        if (i < 0 || i >= count)
            return
        forceActiveFocus()
        positionViewAtIndex(i, ListView.Contain)
        const row = rowAt(i)
        pendingIndex = row ? -1 : i
        if (row) {
            cursor = i
            chosen(row)
        } else {
            Qt.callLater(requestVisible)
        }
    }

    function moveBy(delta) {
        const i = pendingIndex >= 0 ? pendingIndex : cursor
        choose(Math.min(count - 1, Math.max(0, i + delta)))
    }

    model: 0
    currentIndex: -1
    clip: true
    reuseItems: true
    activeFocusOnTab: true
    keyNavigationEnabled: false
    boundsBehavior: Flickable.StopAtBounds
    onContentYChanged: Qt.callLater(requestVisible)
    onHeightChanged: Qt.callLater(requestVisible)
    Keys.onUpPressed: moveBy(-1)
    Keys.onDownPressed: moveBy(1)
    Keys.onReturnPressed: choose(Math.max(0, cursor))
    QQC.ScrollBar.vertical: QQC.ScrollBar {}

    component Skeleton: Item {
        id: skeleton
        required property int index
        property bool firstDownload: false
        readonly property color shade: Qt.alpha(Kirigami.Theme.textColor, 0.09)
        width: list.width
        height: firstDownload ? 74 : list.rowHeight
        Rectangle {
            x: 18
            y: skeleton.firstDownload ? 12 : 10
            width: 32
            height: 32
            radius: 16
            color: skeleton.shade
        }
        Column {
            id: bars
            x: 60
            y: skeleton.firstDownload ? 16 : 15
            width: parent.width - x - 16
            spacing: skeleton.firstDownload ? 8 : 9
            Repeater {
                model: skeleton.firstDownload
                    ? [55 + (skeleton.index * 17) % 30, 80 - (skeleton.index * 11) % 25, 65 + (skeleton.index * 7) % 25]
                    : [48 + (skeleton.index * 17) % 30, 78 - (skeleton.index * 11) % 22, 66 + (skeleton.index * 7) % 24]
                Rectangle {
                    required property int modelData
                    width: bars.width * modelData / 100
                    height: 10
                    radius: 5
                    color: skeleton.shade
                }
            }
            Rectangle {
                visible: !skeleton.firstDownload
                width: 64
                height: 16
                radius: 4
                color: skeleton.shade
            }
        }
    }

    Column {
        Repeater {
            model: list.count ? 0 : list.downloading ? Math.ceil(list.height / 74) : list.ready ? 0 : Math.ceil(list.height / list.rowHeight)
            Skeleton { firstDownload: list.downloading }
        }
    }

    delegate: QQC.AbstractButton {
        id: cell
        required property int index
        readonly property var row: list.rowAt(index)
        readonly property bool loaded: !!row
        readonly property bool selected: loaded && (list.multi ? list.selectedIds.includes(row.thread)
                                                              : list.selectedThread === row.thread)
        readonly property bool unread: loaded && row.unread
        readonly property var owner: list.accounts.find(a => a.key === cell.row?.account)
        readonly property var tags: owner?.labels.filter(f => !f.icon && row.labels.includes(f.name)) ?? []
        width: list.width
        height: list.rowHeight
        clip: true
        enabled: loaded
        activeFocusOnTab: false
        hoverEnabled: true
        Accessible.name: loaded ? row.participants + ": " + row.subject : ""
        onClicked: list.multi ? list.toggleRequested(row) : list.choose(index)
        background: Rectangle {
            anchors.fill: parent
            color: Qt.alpha(Kirigami.Theme.highlightColor, cell.selected ? 0.22 : cell.hovered ? 0.09 : 0)
            Rectangle {
                visible: cell.selected
                width: parent.width
                height: 1
                color: Kirigami.Theme.highlightColor
            }
            Rectangle {
                visible: cell.selected
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: Kirigami.Theme.highlightColor
            }
        }
        Skeleton {
            index: cell.index
            visible: !cell.loaded
        }
        Rectangle {
            visible: list.accounts.length > 1 && !!cell.owner
            x: 9
            y: 11
            width: 3
            height: cell.height - 2 * y
            radius: 2
            color: cell.owner?.tint ?? "transparent"
        }
        MouseArea {
            anchors.fill: parent
            onPressAndHold: list.toggleRequested(cell.row)
            onClicked: mouse => {
                if (mouse.modifiers & Qt.ControlModifier)
                    list.toggleRequested(cell.row)
                else
                    cell.click()
            }
        }
        QQC.CheckBox {
            id: check
            visible: cell.loaded && list.multi
            x: 18
            padding: 0
            anchors.verticalCenter: parent.verticalCenter
            checked: cell.selected
            nextCheckState: () => check.checkState
            Accessible.name: cell.Accessible.name
            onClicked: list.toggleRequested(cell.row)
        }
        Avatar {
            id: avatar
            visible: cell.loaded
            x: check.visible ? check.x + check.width + 10 : 18
            y: 7
            size: 32
            name: cell.row?.participants ?? ""
            photoUrl: cell.row?.photoUrl ?? ""
        }
        QQC.Label {
            id: star
            visible: !!cell.row?.starred
            anchors.right: parent.right
            anchors.rightMargin: 16
            anchors.verticalCenter: parent.verticalCenter
            text: "★"
            color: Kirigami.Theme.neutralTextColor
            font.pixelSize: 17
        }
        ColumnLayout {
            anchors.left: avatar.right
            anchors.leftMargin: 10
            anchors.right: parent.right
            anchors.rightMargin: star.visible ? star.width + 26 : 16
            anchors.top: avatar.top
            spacing: 1
            visible: cell.loaded
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                Rectangle {
                    visible: cell.unread
                    color: cell.palette.active.highlight
                    implicitWidth: 8
                    implicitHeight: 8
                    radius: 4
                }
                QQC.Label {
                    Layout.minimumWidth: 0
                    Layout.fillWidth: false
                    textFormat: Text.PlainText
                    text: cell.row?.participants ?? ""
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    font.bold: cell.unread
                }
                QQC.Label {
                    text: cell.row?.count > 1 ? cell.row.count : ""
                    color: list.secondary
                    font.pixelSize: 12
                }
                Item { Layout.fillWidth: true }
                QQC.Label {
                    text: {
                        if (!cell.loaded)
                            return ""
                        const date = new Date(cell.row.time)
                        const now = new Date()
                        if (date.toDateString() === now.toDateString())
                            return Qt.formatTime(date, "HH:mm")
                        return Qt.formatDate(date, now - date < 604800000 ? "ddd" : "d MMM")
                    }
                    color: cell.unread ? Kirigami.Theme.linkColor : list.secondary
                    font.bold: cell.unread
                    font.pixelSize: 12
                }
            }
            QQC.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: cell.row?.subject || qsTr("(No subject)")
                elide: Text.ElideRight
                maximumLineCount: 1
                font.bold: cell.unread
            }
            QQC.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: cell.row?.snippet ?? ""
                elide: Text.ElideRight
                maximumLineCount: 1
                color: list.secondary
                font.pixelSize: 13
            }
            LabelChips {
                visible: woken || labels.length > 0 || attachment.length > 0
                Layout.fillWidth: true
                Layout.topMargin: 2
                labels: cell.tags
                woken: !!cell.row?.woken
                attachment: cell.row?.attachment ?? ""
            }
        }
    }
}
