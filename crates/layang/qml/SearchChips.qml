// SPDX-FileCopyrightText: 2026 Achmad Mahardi
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as Kirigami

// Paint behind the native text so selection, editing and copying use the original query.
Item {
    id: chips
    required property QQC.TextField field
    readonly property bool hasOperators: terms.length > 0
    readonly property var terms: {
        const query = field.text
        const result = []
        // Consume quoted phrases, including unfinished ones, before looking for operators.
        const token = /(?:[^\s(){}"]|"(?:[^"\\]|\\.)*"?)+/g
        const operator = /^-?(?:from|to|cc|bcc|subject|in|is|has|label|category|filename|list|deliveredto|rfc822msgid|before|after|older|newer|older_than|newer_than|larger|smaller|size):/i
        let match
        while ((match = token.exec(query)) !== null) {
            const prefix = operator.exec(match[0])
            if (prefix || /^(OR|AND|AROUND)$/.test(match[0]))
                result.push({start: match.index, value: match.index + (prefix ? prefix[0].length : 0),
                             end: token.lastIndex, keyword: prefix ? "" : match[0]})
        }
        return result
    }

    z: -0.5
    x: field.leftPadding - 3
    width: Math.max(0, field.width - field.rightPadding - x + 3)
    height: field.height
    clip: true
    visible: hasOperators && !field.inputMethodComposing

    readonly property var spans: {
        // Position rectangles are line-relative. Track the caret as Qt scrolls the line.
        const origin = field.cursorRectangle.x - field.positionToRectangle(field.cursorPosition).x - x
        const edge = position => origin + field.positionToRectangle(position).x
        const result = []
        for (const term of terms) {
            const start = edge(term.start), end = edge(term.end)
            const left = Math.min(start, end), right = Math.max(start, end)
            if (right > 0 && left < width)
                result.push({left, right, prefix: edge(term.value) - left, keyword: term.keyword})
        }
        return result
    }

    Repeater {
        model: chips.spans
        Rectangle {
            id: chip
            required property var modelData
            x: modelData.left - 3
            width: modelData.right - modelData.left + 6
            height: Math.min(chips.height - 6, chips.field.cursorRectangle.height + 6)
            anchors.verticalCenter: parent.verticalCenter
            readonly property color tint: modelData.keyword === "AND" ? Kirigami.Theme.positiveTextColor
                                         : modelData.keyword === "OR" ? Kirigami.Theme.neutralTextColor
                                         : chips.field.palette.highlight
            radius: 5
            color: Qt.alpha(tint, modelData.keyword ? 0.32 : 0.24)
            border.color: Qt.alpha(tint, 0.65)
            Rectangle {
                visible: chip.modelData.prefix > 0
                width: Math.min(chip.width, chip.modelData.prefix + 4)
                height: parent.height
                topLeftRadius: chip.radius
                bottomLeftRadius: chip.radius
                color: Qt.alpha(chip.tint, 0.25)
            }
        }
    }
}
