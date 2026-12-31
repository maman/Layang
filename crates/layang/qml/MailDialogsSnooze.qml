// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.dateandtime as DateTime

Kirigami.Dialog {
    id: root
    property var threads: []
    property double nowMs: Date.now()
    property date now: new Date()
    property date today: new Date()
    property date selectedDate: new Date()
    property int month: 0
    property int year: 0
    property int hours: 8
    property int minutes: 0
    property var presets: []

    signal snoozed(var threads, double wake)

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)
    readonly property color frame: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)
    readonly property bool compact: width <= 460
    readonly property string monthLabel: Qt.formatDate(new Date(root.year, root.month, 1), "MMMM yyyy")
    readonly property int calendarRows: weeksNeeded(root.year, root.month)

    function openWith(data) {
        data = data || {}
        threads = Array.isArray(data.threads) ? data.threads.slice() : []
        const baseNow = data.now !== undefined ? new Date(data.now) : new Date()
        nowMs = baseNow.getTime()
        now = baseNow
        today = new Date(baseNow.getFullYear(), baseNow.getMonth(), baseNow.getDate())
        title = qsTr("Snooze Until")

        let chosen = new Date(baseNow.getFullYear(), baseNow.getMonth(), baseNow.getDate() + 1, 8, 0, 0)
        if (data.date !== undefined) {
            const supplied = new Date(data.date)
            if (!isNaN(supplied.getTime()))
                chosen = new Date(supplied.getFullYear(), supplied.getMonth(), supplied.getDate(), supplied.getHours(), supplied.getMinutes(), 0)
        }
        selectedDate = new Date(chosen.getFullYear(), chosen.getMonth(), chosen.getDate())
        month = selectedDate.getMonth()
        year = selectedDate.getFullYear()
        hours = data.hour !== undefined ? Number(data.hour) : 8
        minutes = data.minute !== undefined ? Number(data.minute) : 0
        presets = buildPresets(baseNow)
        open()
        Qt.callLater(() => {
            const field = findNamed(timePicker, "hoursInput")
            if (field) {
                field.forceActiveFocus()
                field.cursorPosition = field.text.length
            }
        })
    }

    function findNamed(item, name) {
        if (!item)
            return null
        if (item.objectName === name)
            return item
        const kids = item.children || []
        for (let i = 0; i < kids.length; ++i) {
            const found = findNamed(kids[i], name)
            if (found)
                return found
        }
        return null
    }

    function buildPresets(baseNow) {
        function at(dayOffset, hour, minute) {
            return new Date(baseNow.getFullYear(), baseNow.getMonth(), baseNow.getDate() + dayOffset, hour, minute, 0, 0)
        }
        function dayTime(date) {
            return Qt.formatDate(date, "ddd d MMM") + ", " + Qt.formatTime(date, "HH:mm")
        }
        const satOffset = (6 - baseNow.getDay() + 7) % 7
        let monOffset = (1 - baseNow.getDay() + 7) % 7
        if (monOffset === 0)
            monOffset = 7
        const later = at(0, 18, 0)
        return [
            { title: qsTr("Later Today"), at: later, when: qsTr("Today, %1").arg(Qt.formatTime(later, "HH:mm")) },
            { title: qsTr("Tomorrow"), at: at(1, 8, 0), when: dayTime(at(1, 8, 0)) },
            { title: qsTr("This Weekend"), at: at(satOffset, 8, 0), when: dayTime(at(satOffset, 8, 0)) },
            { title: qsTr("Next Week"), at: at(monOffset, 8, 0), when: dayTime(at(monOffset, 8, 0)) }
        ]
    }

    function weeksNeeded(y, m) {
        const first = new Date(y, m, 1)
        const offset = (first.getDay() - Qt.locale().firstDayOfWeek + 7) % 7
        const days = new Date(y, m + 1, 0).getDate()
        return Math.ceil((offset + days) / 7)
    }

    function shiftMonth(delta) {
        let m = month + delta
        let y = year
        if (m < 0) {
            m = 11
            y--
        } else if (m > 11) {
            m = 0
            y++
        }
        month = m
        year = y
    }

    function selectDay(cellDate) {
        selectedDate = new Date(cellDate.getFullYear(), cellDate.getMonth(), cellDate.getDate())
    }

    function dayEnabled(cellDate) {
        return cellDate.getTime() >= today.getTime() && cellDate.getMonth() === month && cellDate.getFullYear() === year
    }

    readonly property double customWake: new Date(selectedDate.getFullYear(), selectedDate.getMonth(),
                                                 selectedDate.getDate(), hours, minutes).getTime()

    function snoozeAt(wake) {
        nowMs = Date.now()
        if (wake <= nowMs) return
        snoozed(threads, wake)
        close()
    }

    title: ""
    preferredWidth: 580
    maximumWidth: parent ? Math.max(0, parent.width - 24) : 580
    modal: true
    QQC.Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.42) }
    padding: 0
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
            Item { Layout.fillWidth: true }
            MailDialogsButton {
                text: qsTr("Snooze")
                iconName: "chronometer"
                primary: true
                enabled: root.customWake > root.nowMs
                onClicked: root.snoozeAt(root.customWake)
            }
            MailDialogsButton {
                text: qsTr("Cancel")
                onClicked: root.close()
            }
        }
    }


    Item {
        implicitWidth: 580
        implicitHeight: layout.implicitHeight

        ColumnLayout {
            id: layout
            width: parent.width
            spacing: 0

            ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.topMargin: 4
            Layout.bottomMargin: 16
            spacing: 0

            Rectangle {
                id: presetsBox
                Layout.fillWidth: true
                implicitHeight: presetsColumn.implicitHeight + 2
                radius: 6
                color: palette.base
                border.width: 1
                border.color: root.divider

                ColumnLayout {
                    id: presetsColumn
                    x: 1
                    y: 1
                    width: presetsBox.width - 2
                    spacing: 0
                    Repeater {
                        model: root.presets
                        delegate: QQC.AbstractButton {
                            id: presetRow
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            implicitHeight: 34
                            hoverEnabled: true
                            enabled: modelData.at.getTime() > root.nowMs
                            opacity: enabled ? 1 : 0.45
                            padding: 0
                            background: Rectangle {
                                color: presetRow.hovered || presetRow.visualFocus
                                    ? Qt.alpha(palette.highlight, presetRow.visualFocus ? 0.1 : 0.14)
                                    : "transparent"
                                Rectangle {
                                    visible: presetRow.index > 0
                                    anchors.top: parent.top
                                    width: parent.width
                                    height: 1
                                    color: root.divider
                                }
                            }
                            contentItem: Item {
                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: 12
                                    anchors.rightMargin: 12
                                    spacing: 10
                                    Kirigami.Icon {
                                        source: "chronometer"
                                        color: palette.windowText
                                        implicitWidth: 16
                                        implicitHeight: 16
                                        Layout.alignment: Qt.AlignVCenter
                                    }
                                    QQC.Label {
                                        Layout.fillWidth: true
                                        text: presetRow.modelData.title
                                        textFormat: Text.PlainText
                                        color: palette.windowText
                                        font.pixelSize: 13
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }
                                    QQC.Label {
                                        text: presetRow.modelData.when
                                        textFormat: Text.PlainText
                                        color: Kirigami.Theme.disabledTextColor
                                        font.pixelSize: 12
                                    }
                                }
                            }
                            onClicked: root.snoozeAt(modelData.at.getTime())
                        }
                    }
                }
            }

            QQC.Label {
                Layout.fillWidth: true
                Layout.topMargin: 12
                Layout.bottomMargin: 6
                text: qsTr("Pick Date and Time")
                textFormat: Text.PlainText
                color: Kirigami.Theme.disabledTextColor
                font.bold: true
                font.pixelSize: 13
            }

            GridLayout {
                Layout.fillWidth: true
                columns: root.compact ? 1 : 2
                columnSpacing: 14
                rowSpacing: 14

                Rectangle {
                    id: calCard
                    Layout.alignment: Qt.AlignTop
                    implicitWidth: calColumn.implicitWidth + 18
                    implicitHeight: calColumn.implicitHeight + 18
                    radius: 6
                    color: palette.base
                    border.width: 1
                    border.color: root.divider

                    ColumnLayout {
                        id: calColumn
                        anchors.fill: parent
                        anchors.margins: 9
                        spacing: 0

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.bottomMargin: 6
                            spacing: 0
                            QQC.ToolButton {
                                id: previousMonth
                                implicitWidth: 24
                                implicitHeight: 24
                                display: QQC.AbstractButton.IconOnly
                                text: qsTr("Previous month")
                                Accessible.name: qsTr("Previous month")
                                contentItem: Item {
                                    Kirigami.Icon {
                                        anchors.centerIn: parent
                                        source: "go-previous-symbolic"
                                        color: palette.windowText
                                        implicitWidth: 16
                                        implicitHeight: 16
                                    }
                                }
                                background: Rectangle {
                                    radius: 4
                                    color: previousMonth.hovered || previousMonth.pressed ? Qt.alpha(palette.highlight, 0.14) : "transparent"
                                }
                                onClicked: root.shiftMonth(-1)
                            }
                            Item { Layout.fillWidth: true }
                            QQC.Label {
                                text: root.monthLabel
                                textFormat: Text.PlainText
                                color: palette.windowText
                                font.bold: true
                                font.pixelSize: 13
                                horizontalAlignment: Text.AlignHCenter
                            }
                            Item { Layout.fillWidth: true }
                            QQC.ToolButton {
                                id: nextMonth
                                implicitWidth: 24
                                implicitHeight: 24
                                display: QQC.AbstractButton.IconOnly
                                text: qsTr("Next month")
                                Accessible.name: qsTr("Next month")
                                contentItem: Item {
                                    Kirigami.Icon {
                                        anchors.centerIn: parent
                                        source: "go-next-symbolic"
                                        color: palette.windowText
                                        implicitWidth: 16
                                        implicitHeight: 16
                                    }
                                }
                                background: Rectangle {
                                    radius: 4
                                    color: nextMonth.hovered || nextMonth.pressed ? Qt.alpha(palette.highlight, 0.14) : "transparent"
                                }
                                onClicked: root.shiftMonth(1)
                            }
                        }

                        QQC.DayOfWeekRow {
                            id: dayOfWeek
                            Layout.fillWidth: true
                            Layout.preferredHeight: 20
                            spacing: 2
                            topPadding: 0
                            bottomPadding: 0
                            leftPadding: 0
                            rightPadding: 0
                            locale: Qt.locale()
                            delegate: Item {
                                id: weekdayCell
                                required property var model
                                required property int index
                                implicitWidth: 32
                                implicitHeight: 20
                                QQC.Label {
                                    anchors.fill: parent
                                    text: weekdayCell.model.shortName.substring(0, 2)
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.disabledTextColor
                                    font.pixelSize: 11
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                }
                            }
                        }

                        Item {
                            id: monthWrap
                            Layout.fillWidth: true
                            Layout.topMargin: 2
                            implicitHeight: root.calendarRows * 30 - 2
                            clip: true

                            QQC.MonthGrid {
                                id: monthGrid
                                width: parent.width
                                height: 6 * 30 - 2
                                month: root.month
                                year: root.year
                                locale: Qt.locale()
                                spacing: 2
                                topPadding: 0
                                bottomPadding: 0
                                leftPadding: 0
                                rightPadding: 0
                                delegate: QQC.AbstractButton {
                                    id: dayCell
                                    required property var model
                                    readonly property date cellDate: model.date
                                    readonly property bool inMonth: cellDate.getFullYear() === root.year && cellDate.getMonth() === root.month
                                    readonly property bool isToday: cellDate.getTime() === root.today.getTime()
                                    readonly property bool isSelected: cellDate.getTime() === root.selectedDate.getTime()
                                    readonly property bool isPast: cellDate.getTime() < root.today.getTime()

                                    implicitWidth: 32
                                    implicitHeight: 28
                                    hoverEnabled: true
                                    enabled: root.dayEnabled(cellDate)
                                    opacity: isPast ? 0.45 : (inMonth ? 1 : 0.6)
                                    padding: 0
                                    background: Rectangle {
                                        anchors.fill: parent
                                        radius: 4
                                        color: dayCell.isSelected ? palette.highlight
                                             : dayCell.enabled && dayCell.hovered ? Qt.alpha(palette.highlight, 0.14)
                                             : "transparent"
                                        border.width: dayCell.isToday && !dayCell.isSelected ? 1 : 0
                                        border.color: palette.highlight
                                    }
                                    contentItem: QQC.Label {
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
                                        text: dayCell.model.day
                                        textFormat: Text.PlainText
                                        color: dayCell.isSelected ? palette.highlightedText
                                             : dayCell.enabled ? palette.windowText
                                             : Kirigami.Theme.disabledTextColor
                                        font.pixelSize: 13
                                        font.bold: dayCell.isSelected
                                    }
                                    onClicked: root.selectDay(dayCell.cellDate)
                                }
                            }
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    spacing: 6

                    QQC.Label {
                        text: qsTr("Date")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: 13
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 30
                        radius: 5
                        color: palette.base
                        border.width: 1
                        border.color: root.frame
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            spacing: 6
                            Kirigami.Icon {
                                source: "chronometer"
                                color: palette.windowText
                                implicitWidth: 16
                                implicitHeight: 16
                                Layout.alignment: Qt.AlignVCenter
                            }
                            QQC.Label {
                                Layout.fillWidth: true
                                text: Qt.formatDate(root.selectedDate, "ddd d MMM yyyy")
                                textFormat: Text.PlainText
                                color: palette.windowText
                                font.pixelSize: 13
                                elide: Text.ElideRight
                                maximumLineCount: 1
                            }
                        }
                    }

                    QQC.Label {
                        Layout.topMargin: 0
                        text: qsTr("Time")
                        textFormat: Text.PlainText
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: 13
                    }
                    DateTime.TimePicker {
                        id: timePicker
                        Layout.fillWidth: true
                        hours: root.hours
                        minutes: root.minutes
                        onHoursChanged: {
                            if (root.hours !== hours)
                                root.hours = hours
                        }
                        onMinutesChanged: {
                            if (root.minutes !== minutes)
                                root.minutes = minutes
                        }
                    }
                    QQC.Label {
                        Layout.fillWidth: true
                        text: qsTr("Past days can't be picked. The conversation comes back to the top of the inbox.")
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: 12
                    }
                }
            }
        }
        }
    }
}
