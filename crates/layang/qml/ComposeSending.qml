pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: root

    // Default timeout for a new notice. A queued notice keeps the timeout it
    // started with, so changing this setting never retimes a send in progress.
    property int undoSendSeconds: 5
    // Entries are { token, deadline }. At most 3 are visible; older notices
    // still expire and emit expired(token) so the host can finish the send.
    property var pending: []

    readonly property var visiblePending: {
        const count = Math.min(3, pending.length)
        return pending.slice(pending.length - count)
    }
    readonly property color pillColor: sysPalette.base.hslLightness < 0.5 ? "#31363b" : "#2a2e32"
    readonly property color pillTextColor: "#fcfcfc"
    readonly property color actionColor: "#3daee9"
    readonly property color actionBackground: Qt.rgba(61 / 255, 174 / 255, 233 / 255, 0.14)
    readonly property color actionHoverBackground: Qt.rgba(61 / 255, 174 / 255, 233 / 255, 0.24)

    signal undo(var token)
    signal expired(var token)

    SystemPalette {
        id: sysPalette
        colorGroup: SystemPalette.Active
    }

    anchors.fill: parent
    visible: pending.length > 0
    z: 1000

    function start(token, seconds) {
        const value = seconds === undefined || seconds === null ? undoSendSeconds : Number(seconds)
        const wait = isFinite(value) && value > 0 ? value : 5
        pending = pending.concat([{ token: token, deadline: Date.now() + wait * 1000 }])
    }

    function expireDue() {
        const now = Date.now()
        const remaining = []
        const done = []
        for (let i = 0; i < pending.length; ++i) {
            if (pending[i].deadline <= now)
                done.push(pending[i].token)
            else
                remaining.push(pending[i])
        }
        if (done.length > 0) {
            pending = remaining
            for (let i = 0; i < done.length; ++i)
                expired(done[i])
        }
    }

    function removeToken(token) {
        const remaining = []
        for (let i = 0; i < pending.length; ++i) {
            if (pending[i].token !== token)
                remaining.push(pending[i])
        }
        pending = remaining
    }

    function undoToken(token) {
        removeToken(token)
        undo(token)
    }

    function cancel(token) {
        removeToken(token)
    }

    function finish(token) {
        removeToken(token)
    }

    function clear() {
        pending = []
    }

    Timer {
        id: expiryTimer
        interval: 100
        repeat: true
        running: root.pending.length > 0
        onTriggered: root.expireDue()
    }

    ColumnLayout {
        id: column
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 62
        width: Math.max(0, parent.width - 24)
        spacing: 6

        Repeater {
            model: root.visiblePending
            Kirigami.ShadowedRectangle {
                id: pill
                required property var modelData
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Math.min(implicitWidth, column.width)
                Layout.preferredHeight: implicitHeight
                implicitWidth: pillRow.implicitWidth + 20
                implicitHeight: Math.max(34, pillRow.implicitHeight + 12)
                color: root.pillColor
                radius: 6
                shadow.size: 10
                shadow.yOffset: 2
                shadow.color: Qt.rgba(0, 0, 0, 0.3)

                RowLayout {
                    id: pillRow
                    anchors.fill: parent
                    anchors.leftMargin: 14
                    anchors.rightMargin: 6
                    anchors.topMargin: 6
                    anchors.bottomMargin: 6
                    spacing: 14

                    QQC.Label {
                        Layout.fillWidth: true
                        text: qsTr("Sending…")
                        color: root.pillTextColor
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        wrapMode: Text.NoWrap
                    }

                    QQC.AbstractButton {
                        id: undoButton
                        objectName: "composeUndoSendButton"
                        text: qsTr("Undo")
                        Layout.alignment: Qt.AlignVCenter
                        padding: 0
                        leftPadding: 10
                        rightPadding: 10
                        topPadding: 4
                        bottomPadding: 4
                        hoverEnabled: true
                        background: Rectangle {
                            radius: 4
                            color: undoButton.hovered || undoButton.visualFocus
                                ? root.actionHoverBackground : root.actionBackground
                            border.width: undoButton.visualFocus ? 1 : 0
                            border.color: root.actionColor
                        }
                        contentItem: QQC.Label {
                            text: undoButton.text
                            color: root.actionColor
                            font.bold: true
                            textFormat: Text.PlainText
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                        }
                        Accessible.name: qsTr("Undo send")
                        onClicked: root.undoToken(pill.modelData.token)
                    }
                }
            }
        }
    }
}
