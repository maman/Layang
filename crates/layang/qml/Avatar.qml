// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import QtQuick

Rectangle {
    id: avatar
    required property string name
    required property int size
    property string photoUrl: ""
    implicitWidth: size
    implicitHeight: size
    radius: size / 2
    readonly property string person: name.split(",")[0].split("<")[0].replace(/["']/g, "").trim() || name
    readonly property var words: person.split("@")[0].split(/[\s._-]+/)
    color: {
        if (photo.status === Image.Ready) return "transparent"
        let hash = 0
        for (let i = 0; i < person.length; ++i)
            hash = (hash * 31 + person.charCodeAt(i)) | 0
        return ["#36a9df", "#eb613a", "#9269cb", "#12a377", "#e93d96", "#527fce"][Math.abs(hash) % 6]
    }
    Text {
        anchors.centerIn: parent
        visible: photo.status !== Image.Ready
        textFormat: Text.PlainText
        text: String(avatar.words[0].charAt(0) + (avatar.words.length > 1 ? avatar.words[avatar.words.length - 1].charAt(0) : "")).toUpperCase()
        color: "white"
        font.bold: true
        font.pixelSize: Math.round(avatar.size * 0.38)
    }
    Image {
        id: photo
        anchors.fill: parent
        source: avatar.photoUrl ? "image://people/" + encodeURIComponent(avatar.photoUrl) : ""
        visible: status === Image.Ready
    }
}
