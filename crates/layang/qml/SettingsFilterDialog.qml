pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: root

    property string account: ""
    property var labels: []
    property var preview: []
    property int previewCount: -1
    property bool busy: false
    property string errorText: ""
    property string acceptText: qsTr("Create Filter")

    property string fromText: ""
    property string toText: ""
    property string subjectText: ""
    property string hasWords: ""
    property string doesNotHave: ""
    property bool hasAttachment: false

    property bool skipInbox: false
    property bool markAsRead: false
    property bool star: false
    property bool applyLabel: false
    property string applyLabelName: ""
    property bool neverSpam: false
    property bool categorizeAs: false
    property string category: qsTr("Updates")
    property bool alsoApplyExisting: true
    property var _snapshot: null

    signal action(string name, var data)

    readonly property bool compact: width < 600
    readonly property bool hasCriteria: fromText.trim().length > 0
        || toText.trim().length > 0
        || subjectText.trim().length > 0
        || hasWords.trim().length > 0
        || doesNotHave.trim().length > 0
        || hasAttachment
    readonly property color borderColor: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)
    readonly property color frameColor: Qt.alpha(Kirigami.Theme.textColor, 0.25)

    readonly property var labelNames: {
        let result = []
        for (let i = 0; i < labels.length; ++i) {
            const item = labels[i]
            result.push(typeof item === "string" ? item : (item.name ?? item.id ?? ""))
        }
        return result
    }
    readonly property var categoryNames: [
        qsTr("Updates"),
        qsTr("Forums"),
        qsTr("Promotions"),
        qsTr("Social")
    ]

    readonly property string previewTitle: {
        if (previewCount < 0)
            return qsTr("Preview")
        if (previewCount === 1)
            return qsTr("Preview: 1 matching conversation")
        return qsTr("Preview: %1 matching conversations").arg(previewCount)
    }
    readonly property string alsoApplyText: previewCount === 1
        ? qsTr("Also apply to the 1 existing conversation")
        : qsTr("Also apply to the %1 existing conversations").arg(Math.max(0, previewCount))

    function criteriaData() {
        return {
            account: root.account,
            from: root.fromText,
            to: root.toText,
            subject: root.subjectText,
            hasWords: root.hasWords,
            doesNotHave: root.doesNotHave,
            hasAttachment: root.hasAttachment
        }
    }

    function filterData() {
        return {
            account: root.account,
            from: root.fromText,
            to: root.toText,
            subject: root.subjectText,
            hasWords: root.hasWords,
            doesNotHave: root.doesNotHave,
            hasAttachment: root.hasAttachment,
            skipInbox: root.skipInbox,
            markAsRead: root.markAsRead,
            star: root.star,
            applyLabel: root.applyLabel,
            applyLabelName: root.applyLabel ? root.applyLabelName : "",
            neverSpam: root.neverSpam,
            categorizeAs: root.categorizeAs,
            category: root.categorizeAs ? root.category : "",
            alsoApplyExisting: root.alsoApplyExisting
        }
    }

    function loadFields() {
        fromRow.text = root.fromText
        fromRow.cursorPosition = 0
        toRow.text = root.toText
        toRow.cursorPosition = 0
        subjectRow.text = root.subjectText
        subjectRow.cursorPosition = 0
        hasWordsRow.text = root.hasWords
        hasWordsRow.cursorPosition = 0
        doesNotHaveRow.text = root.doesNotHave
        doesNotHaveRow.cursorPosition = 0
        hasAttachmentRow.checked = root.hasAttachment
        skipRow.checked = root.skipInbox
        readRow.checked = root.markAsRead
        starRow.checked = root.star
        applyLabelRow.checked = root.applyLabel
        applyLabelRow.comboIndex = Math.max(0, root.labelNames.indexOf(root.applyLabelName))
        neverSpamRow.checked = root.neverSpam
        categorizeRow.checked = root.categorizeAs
        categorizeRow.comboIndex = Math.max(0, root.categoryNames.indexOf(root.category))
        alsoApplyBox.checked = root.alsoApplyExisting
        Qt.callLater(() => {
            fromRow.cursorPosition = 0
            toRow.cursorPosition = 0
            subjectRow.cursorPosition = 0
            hasWordsRow.cursorPosition = 0
            doesNotHaveRow.cursorPosition = 0
        })
    }

    function criteriaChanged() {
        previewTimer.restart()
    }

    title: qsTr("New Filter")
    preferredWidth: 720
    showCloseButton: false
    closePolicy: QQC2.Popup.CloseOnEscape
    modal: true

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    onOpened: {
        _snapshot = {
            fromText: fromText,
            toText: toText,
            subjectText: subjectText,
            hasWords: hasWords,
            doesNotHave: doesNotHave,
            hasAttachment: hasAttachment,
            skipInbox: skipInbox,
            markAsRead: markAsRead,
            star: star,
            applyLabel: applyLabel,
            applyLabelName: applyLabelName,
            neverSpam: neverSpam,
            categorizeAs: categorizeAs,
            category: category,
            alsoApplyExisting: alsoApplyExisting
        }
        loadFields()
        previewTimer.restart()
    }

    onRejected: {
        previewTimer.stop()
        if (_snapshot) {
            fromText = _snapshot.fromText
            toText = _snapshot.toText
            subjectText = _snapshot.subjectText
            hasWords = _snapshot.hasWords
            doesNotHave = _snapshot.doesNotHave
            hasAttachment = _snapshot.hasAttachment
            skipInbox = _snapshot.skipInbox
            markAsRead = _snapshot.markAsRead
            star = _snapshot.star
            applyLabel = _snapshot.applyLabel
            applyLabelName = _snapshot.applyLabelName
            neverSpam = _snapshot.neverSpam
            categorizeAs = _snapshot.categorizeAs
            category = _snapshot.category
            alsoApplyExisting = _snapshot.alsoApplyExisting
        }
    }

    onClosed: {
        previewTimer.stop()
        _snapshot = null
    }

    background: Kirigami.ShadowedRectangle {
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor
        radius: 7
        border.width: 1
        border.color: root.frameColor
        shadow.size: 28
        shadow.yOffset: 4
        shadow.color: Qt.rgba(0, 0, 0, 0.4)
    }

    QQC2.Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.42)
    }

    header: Item {
        implicitHeight: 48

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 18
            anchors.rightMargin: 12
            spacing: 8

            QQC2.Label {
                Layout.fillWidth: true
                text: root.title
                elide: Text.ElideRight
                font.pixelSize: 17
                textFormat: Text.PlainText
            }

            QQC2.ToolButton {
                icon.name: "window-close-symbolic"
                display: QQC2.AbstractButton.IconOnly
                text: qsTr("Close")
                Accessible.name: text
                flat: true
                implicitWidth: 30
                implicitHeight: 30
                onClicked: root.reject()
            }
        }

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }
    }

    // FormCardDialog's body is the View surface between the Window-coloured
    // header and footer.
    Rectangle {
        id: body
        implicitWidth: 0
        implicitHeight: contentColumn.implicitHeight
        height: implicitHeight
        color: Kirigami.Theme.backgroundColor
        Kirigami.Theme.colorSet: Kirigami.Theme.View
        Kirigami.Theme.inherit: false

        ColumnLayout {
            id: contentColumn
            width: parent.width
            spacing: 0

            GridLayout {
                Layout.fillWidth: true
                columns: root.compact ? 1 : 2
                columnSpacing: 0
                rowSpacing: 0

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 300
                    Layout.alignment: Qt.AlignTop
                    implicitHeight: matchesColumn.implicitHeight
                    color: "transparent"

                    ColumnLayout {
                        id: matchesColumn
                        width: parent.width
                        spacing: 0

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: qsTr("Matches")
                            font.bold: true
                            font.pixelSize: 13
                            color: Kirigami.Theme.disabledTextColor
                            leftPadding: 18
                            rightPadding: 18
                            topPadding: 12
                            bottomPadding: 6
                        }

                        FieldRow {
                            id: fromRow
                            label: qsTr("From")
                            placeholder: qsTr("Anyone")
                            compact: root.compact
                            onEdited: {
                                root.fromText = fromRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: toRow
                            label: qsTr("To")
                            placeholder: qsTr("Anyone")
                            compact: root.compact
                            onEdited: {
                                root.toText = toRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: subjectRow
                            label: qsTr("Subject")
                            placeholder: qsTr("Any subject")
                            compact: root.compact
                            onEdited: {
                                root.subjectText = subjectRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: hasWordsRow
                            label: qsTr("Has the Words")
                            placeholder: qsTr("Anything")
                            compact: root.compact
                            onEdited: {
                                root.hasWords = hasWordsRow.text
                                root.criteriaChanged()
                            }
                        }

                        FieldRow {
                            id: doesNotHaveRow
                            label: qsTr("Doesn't Have")
                            placeholder: qsTr("Nothing excluded")
                            compact: root.compact
                            onEdited: {
                                root.doesNotHave = doesNotHaveRow.text
                                root.criteriaChanged()
                            }
                        }

                        ActionRow {
                            id: hasAttachmentRow
                            text: qsTr("Has attachment")
                            onChanged: {
                                root.hasAttachment = checked
                                root.criteriaChanged()
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 300
                    Layout.alignment: Qt.AlignTop
                    implicitHeight: actionsColumn.implicitHeight
                    color: "transparent"

                    Rectangle {
                        visible: !root.compact
                        width: 1
                        height: parent.height
                        color: root.borderColor
                    }

                    Rectangle {
                        visible: root.compact
                        width: parent.width
                        height: 1
                        color: root.borderColor
                    }

                    ColumnLayout {
                        id: actionsColumn
                        width: parent.width
                        spacing: 0

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: qsTr("Do This")
                            font.bold: true
                            font.pixelSize: 13
                            color: Kirigami.Theme.disabledTextColor
                            leftPadding: 18
                            rightPadding: 18
                            topPadding: 12
                            bottomPadding: 6
                        }

                        ActionRow {
                            id: skipRow
                            text: qsTr("Skip the Inbox (archive it)")
                            onChanged: root.skipInbox = checked
                        }

                        ActionRow {
                            id: readRow
                            text: qsTr("Mark as read")
                            onChanged: root.markAsRead = checked
                        }

                        ActionRow {
                            id: starRow
                            text: qsTr("Star it")
                            onChanged: root.star = checked
                        }

                        ActionRow {
                            id: applyLabelRow
                            text: qsTr("Apply the label")
                            showCombo: true
                            comboModel: root.labelNames
                            onChanged: {
                                root.applyLabel = checked
                                if (comboText.length > 0)
                                    root.applyLabelName = comboText
                            }
                            onComboActivated: {
                                root.applyLabel = checked
                                root.applyLabelName = comboText
                            }
                        }

                        ActionRow {
                            id: neverSpamRow
                            text: qsTr("Never send it to Spam")
                            onChanged: root.neverSpam = checked
                        }

                        ActionRow {
                            id: categorizeRow
                            text: qsTr("Categorize as")
                            showCombo: true
                            comboModel: root.categoryNames
                            onChanged: {
                                root.categorizeAs = checked
                                if (comboText.length > 0)
                                    root.category = comboText
                            }
                            onComboActivated: {
                                root.categorizeAs = checked
                                root.category = comboText
                            }
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: root.borderColor
            }

            QQC2.Label {
                Layout.fillWidth: true
                text: root.previewTitle
                font.bold: true
                font.pixelSize: 13
                color: Kirigami.Theme.disabledTextColor
                leftPadding: 18
                rightPadding: 18
                topPadding: 12
                bottomPadding: 6
            }

            Repeater {
                model: root.preview ? root.preview.slice(0, 3) : []

                Rectangle {
                    id: previewRow
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    implicitHeight: 38
                    color: "transparent"

                    Rectangle {
                        anchors.top: parent.top
                        width: parent.width
                        height: 1
                        color: root.borderColor
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 18
                        anchors.rightMargin: 18
                        spacing: 10

                        Avatar {
                            name: previewRow.modelData?.from ?? ""
                            size: 26
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            textFormat: Text.StyledText
                            text: "<b>" + (previewRow.modelData?.from ?? "") + "</b> · " + (previewRow.modelData?.subject ?? "")
                            elide: Text.ElideRight
                            maximumLineCount: 1
                        }

                        QQC2.Label {
                            textFormat: Text.PlainText
                            text: previewRow.modelData?.time ?? ""
                            color: Kirigami.Theme.disabledTextColor
                            font.pixelSize: 12
                        }
                    }
                }
            }

            Rectangle {
                visible: root.previewCount > 0
                Layout.fillWidth: true
                implicitHeight: alsoApplyBox.implicitHeight + 12
                color: Kirigami.Theme.alternateBackgroundColor
                border.width: 0

                Rectangle {
                    anchors.top: parent.top
                    width: parent.width
                    height: 1
                    color: root.borderColor
                }

                QQC2.CheckBox {
                    id: alsoApplyBox
                    x: 14
                    y: 6
                    text: root.alsoApplyText
                    onToggled: root.alsoApplyExisting = checked
                }
            }

            Kirigami.InlineMessage {
                visible: root.errorText.length > 0
                Layout.fillWidth: true
                Layout.margins: 12
                type: Kirigami.MessageType.Error
                text: root.errorText
            }
        }
    }

    footer: Item {
        implicitHeight: 52

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: root.borderColor
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            anchors.topMargin: 10
            anchors.bottomMargin: 10
            spacing: 6

            QQC2.Label {
                Layout.leftMargin: 6
                Layout.fillWidth: true
                text: qsTr("Saved to Gmail, so it works on every device")
                color: Kirigami.Theme.disabledTextColor
                font.pixelSize: 12
                elide: Text.ElideRight
            }

            QQC2.Button {
                text: root.acceptText
                highlighted: true
                Accessible.defaultButton: true
                enabled: root.hasCriteria && !root.busy
                onClicked: root.action("createFilter", root.filterData())
            }

            QQC2.Button {
                text: qsTr("Cancel")
                onClicked: root.reject()
            }
        }
    }

    Timer {
        id: previewTimer
        interval: 250
        onTriggered: {
            if (root.opened)
                root.action("previewFilter", root.criteriaData())
        }
    }

    component FieldRow: Rectangle {
        id: fieldRow

        property string label
        property string placeholder
        property alias text: edit.text
        property alias cursorPosition: edit.cursorPosition
        property bool compact: false
        signal edited()

        Layout.fillWidth: true
        implicitHeight: fieldGrid.implicitHeight + 12
        color: "transparent"

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }

        GridLayout {
            id: fieldGrid
            x: 18
            y: 6
            width: parent.width - 36
            columns: fieldRow.compact ? 1 : 2
            columnSpacing: 12
            rowSpacing: fieldRow.compact ? 4 : 0

            QQC2.Label {
                Layout.preferredWidth: fieldRow.compact ? -1 : 110
                Layout.fillWidth: fieldRow.compact
                textFormat: Text.PlainText
                text: fieldRow.label
                elide: Text.ElideRight
                wrapMode: Text.Wrap
            }

            QQC2.TextField {
                id: edit
                Layout.fillWidth: true
                placeholderText: fieldRow.placeholder
                onTextEdited: fieldRow.edited()
            }
        }
    }

    component ActionRow: Rectangle {
        id: actionRow

        property string text
        property bool showCombo: false
        property var comboModel: []
        property alias checked: box.checked
        property alias comboText: combo.currentText
        property alias comboIndex: combo.currentIndex

        signal changed()
        signal comboActivated()

        Layout.fillWidth: true
        implicitHeight: actionLayout.implicitHeight + 12
        color: "transparent"

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.borderColor
        }

        RowLayout {
            id: actionLayout
            x: 18
            y: 6
            width: parent.width - 36
            spacing: 12

            QQC2.CheckBox {
                id: box
                Layout.fillWidth: true
                text: actionRow.text
                onToggled: actionRow.changed()
            }

            QQC2.ComboBox {
                id: combo
                visible: actionRow.showCombo
                enabled: box.checked
                model: actionRow.comboModel
                Layout.preferredWidth: 140
                Layout.maximumWidth: 180
                onActivated: actionRow.comboActivated()
            }
        }
    }

}
