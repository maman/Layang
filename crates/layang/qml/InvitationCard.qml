// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

QQC.Frame {
    id: card
    required property var event
    required property bool offline
    signal respond(string answer)
    property bool changing: false
    onEventChanged: changing = false
    readonly property bool inactive: !!event.cancelled || !!event.superseded
    readonly property bool choosing: changing || !event.answer || !!event.pending
    readonly property string organizer: event.organizer_name || event.organizer || qsTr("The organizer")
    readonly property date start: local(event.start)
    readonly property string when: interval(event.start, event.end)
    readonly property string previous: interval(event.previous_start, event.previous_end)
    readonly property bool moved: !!previous && when !== previous
    readonly property var answers: ({accepted: qsTr("Yes"), tentative: qsTr("Maybe"), declined: qsTr("No")})
    readonly property string original: {
        if (!event.timezone || !event.start || event.start.length <= 10) return ""
        const time = event.start.slice(11, 16)
        if (time === Qt.formatTime(start, "HH:mm")) return ""
        const city = zone => zone.split("/").pop().replace(/_/g, " ")
        return qsTr("Your time (%1) · %2 for the organizer (%3)").arg(city(event.localZone))
            .arg(time + (event.end ? "–" + event.end.slice(11, 16) : "")).arg(city(event.timezone))
    }
    function local(value) {
        return new Date(value?.length === 10 ? value + "T00:00:00" : value || NaN)
    }
    function interval(a, b) {
        if (!a) return ""
        const begin = local(a), end = local(b)
        const date = "ddd d MMM yyyy", format = a.length === 10 ? date : date + ", HH:mm"
        let label = Qt.formatDateTime(begin, format)
        if (b && b !== a) label += "–" + Qt.formatDateTime(end, begin.toDateString() === end.toDateString() ? "HH:mm" : format)
        return label
    }
    readonly property string guestSummary: {
        const guests = event.guests ?? []
        const counts = {accepted: 0, tentative: 0, declined: 0, awaiting: 0}
        for (const guest of guests) ++counts[guest.answer || "awaiting"]
        const totals = []
        if (counts.accepted) totals.push(qsTr("%1 yes").arg(counts.accepted))
        if (counts.tentative) totals.push(qsTr("%1 maybe").arg(counts.tentative))
        if (counts.declined) totals.push(qsTr("%1 no").arg(counts.declined))
        if (counts.awaiting) totals.push(qsTr("%1 awaiting").arg(counts.awaiting))
        return (guests.length === 1 ? qsTr("1 guest") : qsTr("%1 guests").arg(guests.length)) + " · " + totals.join(", ")
    }
    padding: 1
    background: Rectangle { color: card.palette.base; radius: 6; border.color: Qt.alpha(card.palette.text, 0.2) }
    contentItem: ColumnLayout {
        spacing: 0
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: card.inactive || !!card.event.updated
            type: card.event.cancelled ? Kirigami.MessageType.Error : Kirigami.MessageType.Information
            readonly property string who: card.organizer.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            text: card.event.cancelled ? qsTr("%1 cancelled this event.").arg(who)
                : card.event.superseded ? qsTr("A newer invitation is available.")
                : card.moved ? qsTr("%1 changed the time. It was <s>%2</s>.").arg(who).arg(card.previous)
                : qsTr("%1 updated this event.").arg(who)
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 14
            spacing: 14
            opacity: card.inactive ? 0.6 : 1
            Rectangle {
                visible: !!card.event.start
                Layout.alignment: Qt.AlignTop
                implicitWidth: 52; implicitHeight: 68
                radius: 6; color: card.palette.window; border.color: Qt.alpha(card.palette.text, 0.18)
                Column {
                    width: parent.width
                    Rectangle {
                        width: parent.width; height: 19; radius: 4; color: Kirigami.Theme.highlightColor
                        QQC.Label { anchors.centerIn: parent; text: Qt.formatDate(card.start, "MMM").toUpperCase(); font.bold: true; font.pixelSize: 11; color: "white" }
                    }
                    QQC.Label { anchors.horizontalCenter: parent.horizontalCenter; text: Qt.formatDate(card.start, "d"); font.bold: true; font.pixelSize: 22 }
                    QQC.Label { anchors.horizontalCenter: parent.horizontalCenter; text: Qt.formatDate(card.start, "ddd"); font.pixelSize: 11; opacity: 0.8 }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 6
                QQC.Label {
                    Layout.fillWidth: true
                    text: card.event.summary || qsTr("Invitation")
                    textFormat: Text.PlainText; wrapMode: Text.Wrap
                    font.bold: true; font.pixelSize: 15; font.strikeout: !!card.event.cancelled
                }
                Repeater {
                    model: ["view-calendar", "mark-location", "organizer", "system-users"]
                    RowLayout {
                        id: detail
                        required property int index
                        required property string modelData
                        Layout.fillWidth: true
                        spacing: 8
                        visible: [!!card.when, !!card.event.location, true, !!card.event.guests?.length][index]
                        Kirigami.Icon { visible: detail.index !== 2; source: visible ? detail.modelData : ""; implicitWidth: 16; implicitHeight: 16; Layout.alignment: Qt.AlignTop }
                        Avatar { visible: detail.index === 2; size: 18; name: card.organizer; photoUrl: visible ? card.event.photoUrl ?? "" : "" }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            QQC.Label {
                                Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText
                                font.bold: detail.index === 0 && card.moved
                                text: [card.when, card.event.location ?? "", qsTr("%1 · organizer").arg(card.organizer), card.guestSummary][detail.index]
                            }
                            QQC.Label {
                                Layout.fillWidth: true; wrapMode: Text.Wrap; textFormat: Text.PlainText
                                visible: detail.index === 0 && !!card.original
                                text: card.original; opacity: 0.72; font.pixelSize: 12
                            }
                        }
                    }
                }
            }
        }
        Kirigami.Separator { Layout.fillWidth: true; visible: !card.inactive }
        QQC.Control {
            Layout.fillWidth: true
            visible: !card.inactive
            padding: 10
            background: Rectangle { color: card.palette.alternateBase; radius: 5 }
            contentItem: Flow {
                spacing: 10
                RowLayout {
                    visible: card.choosing
                    spacing: 6
                    QQC.Label { text: qsTr("Going?"); font.bold: true }
                    Repeater {
                        model: ["accepted", "tentative", "declined"]
                        QQC.Button {
                            id: answer
                            required property string modelData
                            text: card.answers[modelData]
                            checked: card.event.answer === modelData && !card.event.failed
                            Rectangle {
                                anchors.fill: parent
                                anchors.margins: 1
                                visible: answer.checked
                                radius: 4
                                color: Qt.alpha(Kirigami.Theme.highlightColor, 0.2)
                                border.color: Kirigami.Theme.highlightColor
                            }
                            icon.name: checked ? "dialog-ok-apply" : ""
                            onClicked: if (!checked) card.respond(modelData)
                        }
                    }
                }
                RowLayout {
                    visible: !!card.event.pending
                    height: 32; opacity: 0.8
                    Kirigami.Icon { source: "clock"; implicitWidth: 16; implicitHeight: 16 }
                    QQC.Label { text: card.offline ? qsTr("Sends when you're back online") : qsTr("Response queued") }
                }
                RowLayout {
                    visible: !card.choosing
                    width: parent.width
                    Kirigami.Icon { source: card.event.failed ? "dialog-warning" : "dialog-ok-apply"; implicitWidth: 16; implicitHeight: 16 }
                    QQC.Label {
                        Layout.fillWidth: true; wrapMode: Text.Wrap; font.bold: true
                        color: card.event.failed ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.positiveTextColor
                        text: card.event.failed ? qsTr("Response not confirmed") : card.event.answer === "accepted" ? qsTr("You're going")
                            : card.event.answer === "tentative" ? qsTr("You might go") : qsTr("You're not going")
                    }
                    QQC.Button { text: qsTr("Change"); onClicked: card.changing = true }
                }
            }
        }
    }
}
