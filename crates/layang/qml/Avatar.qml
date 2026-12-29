import QtQuick

Rectangle {
    id: avatar
    required property string name
    required property int size
    implicitWidth: size
    implicitHeight: size
    radius: size / 2
    readonly property string person: name.split(",")[0].split("<")[0].replace(/["']/g, "").trim() || name
    readonly property var words: person.split("@")[0].split(/[\s._-]+/)
    color: {
        let hash = 0
        for (let i = 0; i < person.length; ++i)
            hash = (hash * 31 + person.charCodeAt(i)) | 0
        return ["#36a9df", "#eb613a", "#9269cb", "#12a377", "#e93d96", "#527fce"][Math.abs(hash) % 6]
    }
    Text {
        anchors.centerIn: parent
        textFormat: Text.PlainText
        text: (avatar.words[0].charAt(0) + (avatar.words.length > 1 ? avatar.words[avatar.words.length - 1].charAt(0) : "")).toUpperCase()
        color: "white"
        font.bold: true
        font.pixelSize: Math.round(avatar.size * 0.38)
    }
}
