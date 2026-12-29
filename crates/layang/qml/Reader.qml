pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import QtWebEngine
import org.kde.kirigami as Kirigami

Item {
    id: reader
    required property var folders
    required property color secondary
    property var row: null
    property var messages: []
    property string subject: ""
    property string messageId: ""
    property string requestedUrl: ""
    property string loadedUrl: ""
    property bool failed: false
    readonly property double thread: row?.thread ?? -1
    readonly property int inset: width < 600 ? 14 : 22

    function switchMessage(id) {
        loadedUrl = ""
        requestedUrl = ""
        browser.stop()
        failed = false
        messageId = id
        if (id)
            mailbox.read(id)
    }

    function select(item) {
        switchMessage("")
        messages = []
        row = item
        subject = row?.subject ?? ""
        if (row)
            mailbox.open(thread)
    }

    function showThread(event) {
        if (event.thread !== thread)
            return
        subject = event.subject ?? ""
        messages = event.messages
        if (messages.length) {
            switchMessage(messages[messages.length - 1].id)
            Qt.callLater(headers.positionViewAtEnd)
        } else {
            failed = true
        }
    }

    function showBody(event) {
        if (!messageId || event.id !== messageId || requestedUrl)
            return
        if (event.type === "bodyError" || !/^mail:\/\/body\/[0-9]+$/.test(event.url)) {
            failed = true
            return
        }
        requestedUrl = event.url
        browser.url = requestedUrl
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - 40
        visible: !reader.row
        icon.name: "mail-message"
        text: qsTr("No conversation selected")
        explanation: qsTr("Select a conversation in the list to read it here.")
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: reader.inset
        visible: !!reader.row
        spacing: 8
        QQC.Label {
            Layout.fillWidth: true
            textFormat: Text.PlainText
            text: reader.subject || qsTr("(No subject)")
            font.pixelSize: 20
            font.bold: true
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 5
            spacing: 7
            LabelChips {
                visible: labels.length > 0
                Layout.maximumWidth: reader.width * 0.4
                labels: reader.row ? reader.folders.filter(f => !f.icon && reader.row.labels.includes(f.name)) : []
            }
            QQC.Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: reader.row ? (reader.row.count === 1 ? qsTr("1 message") : qsTr("%1 messages").arg(reader.row.count)) + " · " + reader.row.participants : ""
                color: reader.secondary
                elide: Text.ElideRight
                maximumLineCount: 1
                font.pixelSize: 13
            }
        }
        Rectangle {
            id: card
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: 6
            border.color: Qt.alpha(Kirigami.Theme.textColor, 0.18)
            color: "transparent"
            ListView {
                id: headers
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.margins: 1
                height: Math.min(contentHeight, parent.height * 0.4)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: reader.messages
                QQC.ScrollBar.vertical: QQC.ScrollBar {}
                delegate: QQC.AbstractButton {
                    id: header
                    required property var modelData
                    readonly property bool expanded: reader.messageId === modelData.id
                    width: headers.width
                    height: expanded ? 60 : 45
                    hoverEnabled: true
                    Accessible.name: modelData.from
                    onClicked: reader.switchMessage(modelData.id)
                    background: Rectangle {
                        color: header.hovered || header.visualFocus ? Qt.alpha(Kirigami.Theme.highlightColor, 0.12)
                            : Qt.alpha(Kirigami.Theme.textColor, header.expanded ? 0 : 0.04)
                        Rectangle {
                            anchors.bottom: parent.bottom
                            height: 1
                            width: parent.width
                            color: card.border.color
                        }
                    }
                    contentItem: RowLayout {
                        spacing: 10
                        Avatar {
                            Layout.leftMargin: 12
                            size: header.expanded ? 38 : 26
                            name: header.modelData.from
                        }
                        QQC.Label {
                            Layout.fillWidth: header.expanded
                            Layout.maximumWidth: header.expanded ? headers.width : headers.width * 0.27
                            textFormat: Text.PlainText
                            text: header.modelData.from
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            font.bold: header.expanded
                        }
                        QQC.Label {
                            visible: !header.expanded
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            text: header.modelData.snippet
                            maximumLineCount: 1
                            elide: Text.ElideRight
                            color: reader.secondary
                        }
                        QQC.Label {
                            Layout.rightMargin: 13
                            text: {
                                const date = new Date(header.modelData.time)
                                const today = new Date()
                                if (date.toDateString() === today.toDateString())
                                    return qsTr("Today %1").arg(Qt.formatTime(date, "HH:mm"))
                                today.setHours(0, 0, 0, 0)
                                const weekStart = new Date(today)
                                weekStart.setDate(today.getDate() - 6)
                                return Qt.formatDateTime(date, date >= weekStart && date < today
                                    ? "dddd HH:mm" : "d MMM HH:mm")
                            }
                            color: reader.secondary
                            font.pixelSize: 12
                        }
                    }
                }
            }
            Item {
                anchors.top: headers.bottom
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.margins: 8
                QQC.Label {
                    anchors.centerIn: parent
                    visible: reader.failed
                    text: qsTr("Could not load this message")
                    color: reader.secondary
                }
                WebEngineView {
                    id: browser
                    anchors.fill: parent
                    profile: mailProfile
                    settings.javascriptEnabled: false
                    settings.javascriptCanOpenWindows: false
                    settings.focusOnNavigationEnabled: false
                    visible: reader.loadedUrl !== "" && reader.loadedUrl === reader.requestedUrl && url.toString() === reader.loadedUrl
                    onContextMenuRequested: request => request.accepted = true
                    onNewWindowRequested: request => { /* Never open a new view. */ }
                    onLoadingChanged: info => {
                        if (!reader.requestedUrl || info.url.toString() !== reader.requestedUrl)
                            return
                        if (info.status === WebEngineView.LoadSucceededStatus)
                            reader.loadedUrl = reader.requestedUrl
                        else {
                            reader.loadedUrl = ""
                            reader.failed = info.status === WebEngineView.LoadFailedStatus
                        }
                    }
                }
            }
        }
    }
}
