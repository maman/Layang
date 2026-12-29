pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ListView {
    id: list
    required property var folders
    required property color secondary
    required property double selectedThread
    signal chosen(var row)
    readonly property int rowHeight: 5.5 * Kirigami.Units.gridUnit
    property var pages: ({})
    property int pendingIndex: -1
    property int cursor: -1
    property bool ready: false

    function reset(total, changedFolder) {
        const previous = contentY - originY
        pages = {}
        pendingIndex = -1
        ready = !changedFolder
        model = total
        if (changedFolder) {
            cursor = -1
            positionViewAtBeginning()
        } else if (previous > 0 && count) {
            contentY = originY + Math.max(0, Math.min(previous, count * rowHeight - height))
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
                mailbox.page(offset)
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

    QQC.Label {
        anchors.centerIn: parent
        visible: !list.count
        text: list.ready ? qsTr("No conversations") : qsTr("Loading…")
        color: list.secondary
    }

    delegate: QQC.AbstractButton {
        id: cell
        required property int index
        readonly property var row: list.rowAt(index)
        readonly property bool loaded: !!row
        readonly property bool selected: loaded && list.selectedThread === row.thread
        readonly property bool unread: loaded && row.unread
        readonly property var tags: loaded ? list.folders.filter(f => !f.icon && row.labels.includes(f.name)) : []
        width: list.width
        height: list.rowHeight
        enabled: loaded
        activeFocusOnTab: false
        hoverEnabled: true
        Accessible.name: loaded ? row.participants + ": " + row.subject : ""
        onClicked: list.choose(index)
        background: Rectangle {
            anchors.fill: parent
            anchors.margins: 2
            anchors.leftMargin: 6
            anchors.rightMargin: 6
            radius: 5
            color: Qt.alpha(Kirigami.Theme.highlightColor, cell.selected ? 0.22 : cell.hovered ? 0.09 : 0)
            border.color: cell.selected ? Kirigami.Theme.highlightColor : "transparent"
        }
        QQC.Label {
            visible: !cell.loaded
            anchors.centerIn: parent
            text: qsTr("Loading…")
            color: list.secondary
        }
        Avatar {
            id: avatar
            visible: cell.loaded
            x: 18
            y: 10
            size: 32
            name: cell.row?.participants ?? ""
        }
        ColumnLayout {
            anchors.left: avatar.right
            anchors.leftMargin: 10
            anchors.right: parent.right
            anchors.rightMargin: 17
            anchors.verticalCenter: parent.verticalCenter
            spacing: 1
            visible: cell.loaded
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                Rectangle {
                    visible: cell.unread
                    color: Kirigami.Theme.highlightColor
                    implicitWidth: 8
                    implicitHeight: 8
                    radius: 4
                }
                QQC.Label {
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
            RowLayout {
                Layout.fillWidth: true
                QQC.Label {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    text: cell.row?.snippet ?? ""
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    color: list.secondary
                    font.pixelSize: 13
                }
                QQC.Label {
                    visible: !!cell.row?.starred
                    text: "★"
                    color: "#ff8100"
                    font.pixelSize: 15
                }
            }
            LabelChips {
                visible: cell.tags.length > 0
                Layout.fillWidth: true
                Layout.topMargin: 2
                labels: cell.tags
            }
        }
    }
}
