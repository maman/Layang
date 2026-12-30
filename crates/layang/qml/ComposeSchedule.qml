// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.dateandtime

Kirigami.Dialog {
    id: root
    objectName: "composeScheduleDialog"
    property bool formValid: true
    property double baseNowMs: 0
    property date selectedDate: new Date()
    property int hour: 8
    property int minute: 0
    property bool syncingTime: false
    property int selectedPreset: 2
    property int viewYear: 2000
    property int viewMonth: 0

    signal scheduled(double when)

    SystemPalette {
        id: sysPalette
        colorGroup: SystemPalette.Active
    }

    readonly property bool dark: sysPalette.base.hslLightness < 0.5
    readonly property color windowColor: sysPalette.window
    readonly property color viewColor: sysPalette.base
    readonly property color buttonColor: sysPalette.button
    readonly property color textColor: Kirigami.Theme.textColor
    readonly property color dimColor: Kirigami.Theme.disabledTextColor
    readonly property color highlightColor: Kirigami.Theme.highlightColor
    readonly property color highlightedTextColor: Kirigami.Theme.highlightedTextColor
    readonly property color sepColor: Qt.alpha(Kirigami.Theme.textColor, 0.16)
    readonly property color buttonBorderColor: Qt.alpha(Kirigami.Theme.textColor, 0.28)
    readonly property color selectionColor: Qt.alpha(Kirigami.Theme.highlightColor, dark ? 0.30 : 0.24)

    readonly property date baseDate: new Date(baseNowMs)
    readonly property date todayStart: {
        const base = new Date(baseNowMs)
        return new Date(base.getFullYear(), base.getMonth(), base.getDate())
    }
    readonly property double selectedTimestamp: {
        const d = new Date(selectedDate)
        d.setHours(hour, minute, 0, 0)
        return d.getTime()
    }
    readonly property bool canConfirm: formValid && hour >= 0 && hour <= 23
        && minute >= 0 && minute <= 59 && selectedTimestamp > baseNowMs

    readonly property var presets: {
        const base = new Date(baseNowMs)
        const at = (daysAhead, h) => new Date(base.getFullYear(), base.getMonth(), base.getDate() + daysAhead, h, 0, 0, 0)
        const mondayOffset = ((1 - base.getDay() + 7) % 7) || 7
        return [
            { label: qsTr("Tomorrow Morning"), date: at(1, 8) },
            { label: qsTr("Tomorrow Afternoon"), date: at(1, 13) },
            { label: qsTr("Monday Morning"), date: at(mondayOffset, 8) }
        ]
    }

    title: qsTr("Schedule Send")
    preferredWidth: 580
    modal: true
    padding: 0
    closePolicy: QQC.Popup.CloseOnEscape | QQC.Popup.CloseOnReleaseOutside

    QQC.Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.42)
    }

    function pad2(value) {
        return value < 10 ? "0" + value : "" + value
    }

    function presetWhenText(d) {
        return Qt.formatDate(d, "ddd d MMM") + ", " + pad2(d.getHours()) + ":" + pad2(d.getMinutes())
    }

    function syncTimePicker() {
        syncingTime = true
        timePicker.hours = hour
        timePicker.minutes = minute
        syncingTime = false
    }

    function applyPreset(index) {
        const items = presets
        if (index < 0 || index >= items.length)
            return
        const picked = items[index].date
        selectedPreset = index
        selectedDate = new Date(picked.getFullYear(), picked.getMonth(), picked.getDate())
        hour = picked.getHours()
        minute = picked.getMinutes()
        viewYear = picked.getFullYear()
        viewMonth = picked.getMonth()
        syncTimePicker()
    }

    function pickDay(dayDate) {
        if (!dayDate)
            return
        const picked = new Date(dayDate)
        if (picked.getTime() < todayStart.getTime())
            return
        selectedDate = new Date(picked.getFullYear(), picked.getMonth(), picked.getDate())
        selectedPreset = -1
        viewYear = picked.getFullYear()
        viewMonth = picked.getMonth()
    }

    function goMonth(delta) {
        let month = viewMonth + delta
        let year = viewYear
        while (month < 0) {
            month += 12
            year -= 1
        }
        while (month > 11) {
            month -= 12
            year += 1
        }
        viewMonth = month
        viewYear = year
    }

    function resetSchedule() {
        const base = new Date()
        baseNowMs = base.getTime()
        viewYear = base.getFullYear()
        viewMonth = base.getMonth()
        selectedDate = new Date(base.getFullYear(), base.getMonth(), base.getDate())
        hour = 8
        minute = 0
        selectedPreset = 2
        syncTimePicker()
        applyPreset(2)
    }

    function acceptSchedule() {
        baseNowMs = Date.now()
        if (!canConfirm)
            return
        const when = selectedTimestamp
        scheduled(when)
        close()
    }

    background: Kirigami.ShadowedRectangle {
        color: root.windowColor
        radius: 7
        border.width: 1
        border.color: root.buttonBorderColor
        shadow.size: 24
        shadow.yOffset: 4
        shadow.color: Qt.rgba(0, 0, 0, root.dark ? 0.5 : 0.3)
    }

    header: Item {
        implicitHeight: 46
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 18
            anchors.rightMargin: 12
            anchors.topMargin: 12
            anchors.bottomMargin: 10
            spacing: 8
            QQC.Label {
                Layout.fillWidth: true
                text: root.title
                font.pixelSize: 16
                color: root.textColor
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
            QQC.ToolButton {
                Layout.preferredWidth: 26
                Layout.preferredHeight: 26
                implicitWidth: 26
                implicitHeight: 26
                flat: true
                display: QQC.ToolButton.IconOnly
                icon.name: "dialog-close"
                icon.width: 16
                icon.height: 16
                Accessible.name: qsTr("Close")
                QQC.ToolTip.text: qsTr("Close")
                onClicked: root.close()
            }
        }
    }

    Item {
        id: scheduleContent
        implicitWidth: 580
        implicitHeight: contentColumn.implicitHeight + 20
        readonly property bool stacked: width < 460

        ColumnLayout {
            id: contentColumn
            x: 18
            y: 4
            width: parent.width - 36
            spacing: 0

            // Presets
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: presetsColumn.implicitHeight + 2
                color: root.viewColor
                radius: 6
                border.width: 1
                border.color: root.sepColor
                clip: true

                Column {
                    id: presetsColumn
                    width: parent.width

                    Repeater {
                        model: root.presets
                        QQC.AbstractButton {
                            id: presetRow
                            required property int index
                            required property var modelData
                            width: presetsColumn.width
                            implicitHeight: 34
                            padding: 0
                            leftPadding: 12
                            rightPadding: 12
                            topPadding: 0
                            bottomPadding: 0
                            hoverEnabled: true
                            onClicked: root.applyPreset(index)
                            background: Rectangle {
                                color: root.selectedPreset === presetRow.index
                                    ? root.selectionColor
                                    : presetRow.hovered ? Qt.alpha(root.highlightColor, 0.08) : "transparent"
                                Rectangle {
                                    visible: presetRow.index > 0
                                    anchors.top: parent.top
                                    width: parent.width
                                    height: 1
                                    color: root.sepColor
                                }
                            }
                            contentItem: RowLayout {
                                spacing: 10
                                Kirigami.Icon {
                                    source: "mail-send"
                                    color: root.textColor
                                    Layout.preferredWidth: 16
                                    Layout.preferredHeight: 16
                                }
                                QQC.Label {
                                    Layout.fillWidth: true
                                    text: presetRow.modelData.label
                                    font.pixelSize: 13
                                    color: root.textColor
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                }
                                QQC.Label {
                                    text: root.presetWhenText(presetRow.modelData.date)
                                    font.pixelSize: 12
                                    color: root.dimColor
                                    textFormat: Text.PlainText
                                }
                            }
                        }
                    }
                }
            }

            Item { Layout.preferredHeight: 12 }

            GridLayout {
                Layout.fillWidth: true
                columns: scheduleContent.stacked ? 1 : 2
                columnSpacing: 14
                rowSpacing: 12

                // Calendar: native QtQuick.Controls DayOfWeekRow + MonthGrid
                Rectangle {
                    Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                    implicitWidth: 254
                    implicitHeight: calColumn.implicitHeight + 16
                    color: root.viewColor
                    radius: 6
                    border.width: 1
                    border.color: root.sepColor

                    Column {
                        id: calColumn
                        x: 8
                        y: 8
                        width: 236
                        spacing: 0

                        RowLayout {
                            width: parent.width
                            height: 24
                            spacing: 0
                            QQC.ToolButton {
                                objectName: "composePrevMonthButton"
                                Layout.preferredWidth: 24
                                Layout.preferredHeight: 24
                                implicitWidth: 24
                                implicitHeight: 24
                                flat: true
                                display: QQC.ToolButton.IconOnly
                                icon.name: "go-previous"
                                icon.width: 16
                                icon.height: 16
                                Accessible.name: qsTr("Previous Month")
                                QQC.ToolTip.text: qsTr("Previous Month")
                                onClicked: root.goMonth(-1)
                            }
                            QQC.Label {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                text: monthGrid.title
                                font.bold: true
                                font.pixelSize: 13
                                color: root.textColor
                                textFormat: Text.PlainText
                            }
                            QQC.ToolButton {
                                objectName: "composeNextMonthButton"
                                Layout.preferredWidth: 24
                                Layout.preferredHeight: 24
                                implicitWidth: 24
                                implicitHeight: 24
                                flat: true
                                display: QQC.ToolButton.IconOnly
                                icon.name: "go-next"
                                icon.width: 16
                                icon.height: 16
                                Accessible.name: qsTr("Next Month")
                                QQC.ToolTip.text: qsTr("Next Month")
                                onClicked: root.goMonth(1)
                            }
                        }

                        Item { width: 1; height: 6 }

                        QQC.DayOfWeekRow {
                            id: weekRow
                            objectName: "composeWeekRow"
                            width: parent.width
                            spacing: 2
                            topPadding: 0
                            bottomPadding: 0
                            leftPadding: 0
                            rightPadding: 0
                            delegate: QQC.Label {
                                required property string shortName
                                width: 32
                                height: 20
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: shortName.length > 2 ? shortName.substring(0, 2) : shortName
                                font.pixelSize: 11
                                color: root.dimColor
                                textFormat: Text.PlainText
                            }
                        }

                        Item { width: 1; height: 2 }

                        QQC.MonthGrid {
                            id: monthGrid
                            objectName: "composeMonthGrid"
                            width: parent.width
                            month: root.viewMonth
                            year: root.viewYear
                            spacing: 2
                            delegate: QQC.AbstractButton {
                                id: dayCell
                                required property var model
                                readonly property bool inMonth: model.month === root.viewMonth && model.year === root.viewYear
                                readonly property bool isToday: model.today === true
                                readonly property bool isPast: new Date(model.date).getTime() < root.todayStart.getTime()
                                readonly property bool isSelected: {
                                    const d = new Date(model.date)
                                    const s = root.selectedDate
                                    return d.getFullYear() === s.getFullYear()
                                        && d.getMonth() === s.getMonth()
                                        && d.getDate() === s.getDate()
                                }
                                implicitWidth: 32
                                implicitHeight: 28
                                padding: 0
                                enabled: !isPast
                                hoverEnabled: true
                                opacity: isPast ? 0.45 : (!inMonth ? 0.6 : 1)
                                Accessible.name: Qt.formatDate(new Date(model.date), "dddd d MMMM yyyy")
                                onClicked: root.pickDay(model.date)
                                background: Rectangle {
                                    radius: 4
                                    color: dayCell.isSelected
                                        ? root.highlightColor
                                        : dayCell.hovered && dayCell.enabled ? root.selectionColor : "transparent"
                                    border.width: dayCell.isToday && !dayCell.isSelected ? 1 : 0
                                    border.color: root.highlightColor
                                }
                                contentItem: QQC.Label {
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                    text: dayCell.model.day
                                    font.pixelSize: 13
                                    font.bold: dayCell.isSelected
                                    color: dayCell.isSelected
                                        ? root.highlightedTextColor
                                        : (dayCell.isPast || !dayCell.inMonth ? root.dimColor : root.textColor)
                                    textFormat: Text.PlainText
                                }
                            }
                        }
                    }
                }

                // Date and time
                ColumnLayout {
                    Layout.fillWidth: !scheduleContent.stacked
                    Layout.alignment: Qt.AlignTop | (scheduleContent.stacked ? Qt.AlignLeft : Qt.AlignTop)
                    spacing: 6

                    QQC.Label {
                        text: qsTr("Date")
                        font.pixelSize: 12
                        color: root.dimColor
                        textFormat: Text.PlainText
                    }

                    Rectangle {
                        id: dateField
                        implicitHeight: 30
                        implicitWidth: dateRow.implicitWidth + 16
                        Layout.fillWidth: !scheduleContent.stacked
                        Layout.preferredWidth: scheduleContent.stacked ? implicitWidth : -1
                        radius: 5
                        color: root.viewColor
                        border.width: 1
                        border.color: root.buttonBorderColor

                        Row {
                            id: dateRow
                            x: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6
                            Kirigami.Icon {
                                source: "chronometer"
                                color: root.textColor
                                width: 16
                                height: 16
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            QQC.Label {
                                text: Qt.formatDate(root.selectedDate, "ddd d MMM yyyy")
                                font.pixelSize: 13
                                color: root.textColor
                                textFormat: Text.PlainText
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }
                    }

                    QQC.Label {
                        text: qsTr("Time")
                        font.pixelSize: 12
                        color: root.dimColor
                        textFormat: Text.PlainText
                        Layout.topMargin: 4
                    }

                    TimePicker {
                        id: timePicker
                        objectName: "composeTimePicker"
                        Layout.fillWidth: !scheduleContent.stacked
                        Layout.fillHeight: false
                        Layout.maximumHeight: implicitHeight
                        hours: 8
                        minutes: 0
                        onHoursChanged: {
                            if (!root.syncingTime) {
                                root.hour = hours
                                root.selectedPreset = -1
                            }
                        }
                        onMinutesChanged: {
                            if (!root.syncingTime) {
                                root.minute = minutes
                                root.selectedPreset = -1
                            }
                        }
                    }
                }
            }
        }
    }

    footer: Item {
        implicitHeight: footerLayout.implicitHeight + 20
        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: root.sepColor
        }
        RowLayout {
            id: footerLayout
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            anchors.topMargin: 10
            spacing: 6
            Item { Layout.fillWidth: true }
            QQC.Button {
                id: scheduleButton
                objectName: "composeScheduleButton"
                text: qsTr("Schedule")
                icon.name: "mail-send"
                highlighted: true
                enabled: root.canConfirm
                Accessible.defaultButton: true
                onClicked: root.acceptSchedule()
            }
            QQC.Button {
                text: qsTr("Cancel")
                onClicked: root.close()
            }
        }
    }
}
