// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.SearchDialog {
    id: root
    property var folders: []
    property var threads: []
    property int conversationCount: 0
    property string source: "Inbox"
    property string queryText: ""
    property string initialQuery: ""
    property var rows: []

    signal moved(var target)
    signal createLabelRequested(string name)

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)
    readonly property color frame: Qt.alpha(palette.windowText, dark ? 0.22 : 0.28)
    readonly property string sourceText: {
        const name = source || "Inbox"
        if (name === "Inbox" || name === "the Inbox")
            return qsTr("the Inbox")
        return name
    }
    readonly property string summary: conversationCount === 1
        ? qsTr("Moves 1 conversation out of %1").arg(sourceText)
        : qsTr("Moves %1 conversations out of %2").arg(conversationCount).arg(sourceText)
    readonly property string trimmedQuery: queryText.trim()

    function openWith(data) {
        data = data || {}
        threads = Array.isArray(data.threads) ? data.threads.slice() : []
        conversationCount = data.threads ? threads.length : (data.count || 0)
        source = data.source || "Inbox"
        initialQuery = data.query || ""
        queryText = initialQuery
        refresh()
        open()
    }

    function applyInitialQuery() {
        if (initialQuery.length > 0) {
            if (text !== initialQuery)
                text = initialQuery
        } else if (text.length > 0) {
            text = ""
        }
        queryText = text
        refresh()
    }

    function refresh() {
        const needle = queryText.trim().toLowerCase()
        const result = []
        const labels = (folders || []).filter(folder => !folder.icon)
        for (const folder of labels) {
            const name = String(folder.name || "")
            if (needle.length > 0 && !name.toLowerCase().includes(needle))
                continue
            const slashes = name.split("/").length - 1
            result.push({
                kind: "label",
                id: String(folder.id),
                name: name,
                tint: folder.tint || palette.highlight,
                depth: Math.max(0, slashes),
                section: summary
            })
        }
        if (needle.length > 0) {
            const exact = labels.some(folder => String(folder.name || "").toLowerCase() === needle)
            if (!exact) {
                result.push({
                    kind: "create",
                    name: trimmedQuery,
                    tint: "",
                    depth: 0,
                    section: summary
                })
            }
        }
        rows = result
        if (rows.length === 0 && needle.length === 0) {
            // An empty folder list still shows the summary context.
        }
    }

    function choose(item) {
        if (!item)
            return
        if (item.kind === "create") {
            createLabelRequested(item.name)
            close()
            return
        }
        moved(item)
        close()
    }

    function chooseCurrent() {
        const item = root.currentItem
        if (item && item["modelData"])
            choose(item["modelData"])
        else if (rows.length > 0)
            choose(rows[0])
    }

    function desiredHeight() {
        let height = 41
        if (rows.length === 0)
            return height + 70
        height += 18 + sectionFont.height + 2 + Kirigami.Units.smallSpacing
        for (const item of rows)
            height += item.kind === "create" ? 37 : 34
        return height + Kirigami.Units.largeSpacing
    }

    FontMetrics { id: sectionFont; font.pixelSize: 12 }

    title: ""
    font.pixelSize: 15
    width: Math.min(460, (parent ? parent.width : 460) - 24)
    height: Math.min(parent ? parent.height - 96 : 340, desiredHeight())
    anchors.centerIn: undefined
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round(72 + Kirigami.Units.gridUnit * 2 * (1 - opacity)) : 72
    modal: true
    QQC.Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.42) }
    padding: 0
    header: null
    footer: null
    standardButtons: QQC.Dialog.NoButton
    searchFieldPlaceholderText: qsTr("Move to label")
    searchFieldRightActions: []
    emptyText: qsTr("No labels found")
    section.property: "section"
    model: rows
    background: MailDialogsBackground {
        Kirigami.ShadowedRectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.margins: 1
            anchors.topMargin: 40
            color: palette.base
            corners.topLeftRadius: 0
            corners.topRightRadius: 0
            corners.bottomLeftRadius: 6
            corners.bottomRightRadius: 6
        }
        QQC.Label {
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.topMargin: 9
            anchors.rightMargin: 14
            z: 10
            height: 21
            leftPadding: 8
            rightPadding: 8
            verticalAlignment: Text.AlignVCenter
            text: qsTr("Move To")
            textFormat: Text.PlainText
            color: palette.windowText
            font.pixelSize: 12
            background: Rectangle {
                radius: 4
                color: palette.button
                border.width: 1
                border.color: root.frame
            }
        }
    }
    onTextChanged: {
        if (root.queryText !== text) {
            root.queryText = text
            root.refresh()
        }
    }
    onAccepted: root.chooseCurrent()

    Connections {
        target: root
        function onOpened() {
            root.applyInitialQuery()
        }
    }

    section.delegate: QQC.Label {
        id: sectionLabel
        required property string section
        width: ListView.view ? ListView.view.width : 400
        leftPadding: 16
        rightPadding: 16
        topPadding: 18
        bottomPadding: 2
        text: sectionLabel.section
        textFormat: Text.PlainText
        color: Kirigami.Theme.disabledTextColor
        font: sectionFont.font
        elide: Text.ElideRight
        maximumLineCount: 1
    }

    delegate: QQC.AbstractButton {
        id: row
        required property var modelData
        required property int index
        readonly property bool current: ListView.isCurrentItem || (root.currentItem === null && index === 0)
        readonly property bool isCreate: row.modelData.kind === "create"

        width: ListView.view ? ListView.view.width : 400
        height: row.isCreate ? 37 : 34
        hoverEnabled: true
        padding: 0
        leftPadding: 16 + (row.modelData.depth || 0) * 22
        rightPadding: 16
        topPadding: row.isCreate ? 4 : 0
        bottomPadding: 0
        activeFocusOnTab: false
        Accessible.name: row.isCreate ? qsTr("Create Label “%1”").arg(root.trimmedQuery) : row.modelData.name
        background: Rectangle {
            anchors.fill: parent
            anchors.leftMargin: 6
            anchors.rightMargin: 6
            anchors.topMargin: row.isCreate ? 0 : 1
            anchors.bottomMargin: row.isCreate ? 0 : 1
            radius: row.isCreate ? 0 : 4
            color: row.current ? Qt.alpha(palette.highlight, 0.24)
                 : row.hovered ? Qt.alpha(palette.highlight, 0.14)
                 : "transparent"
            border.width: row.current ? 1 : 0
            border.color: palette.highlight
            Rectangle {
                visible: row.isCreate
                y: 4
                width: parent.width
                height: 1
                color: root.divider
            }
        }
        contentItem: RowLayout {
            spacing: 10
            Rectangle {
                visible: !row.isCreate
                implicitWidth: 12
                implicitHeight: 12
                radius: 3
                color: row.modelData.tint
                Layout.alignment: Qt.AlignVCenter
            }
            Kirigami.Icon {
                visible: row.isCreate
                source: "list-add"
                color: palette.windowText
                implicitWidth: 16
                implicitHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }
            QQC.Label {
                visible: row.isCreate
                Layout.fillWidth: true
                text: qsTr("Create Label “%1”").arg(root.trimmedQuery)
                textFormat: Text.PlainText
                color: palette.windowText
                font.pixelSize: 13
                elide: Text.ElideRight
                maximumLineCount: 1
            }
            MailDialogsHighlightText {
                visible: !row.isCreate
                Layout.fillWidth: true
                text: row.isCreate ? "" : row.modelData.name
                query: root.queryText
                color: palette.windowText
                pixelSize: 13
            }
            QQC.Label {
                visible: row.current && !row.isCreate
                text: qsTr("Enter")
                color: Kirigami.Theme.disabledTextColor
                font.pixelSize: 12
            }
        }
        onClicked: root.choose(row.modelData)
    }
}
