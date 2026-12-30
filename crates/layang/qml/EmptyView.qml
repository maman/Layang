// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.impl as ControlsImpl
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

Item {
    id: root
    required property string folderId
    required property string folderTitle
    required property string query
    required property bool hasSnoozed
    signal showSnoozed()
    property string searchState: ""

    readonly property bool searching: query.trim().length > 0
    readonly property bool inbox: !searching && (folderId === "INBOX" || folderId === "~primary")
    readonly property bool systemFolder: ["STARRED", "~snoozed", "DRAFT", "SENT", "IMPORTANT", "SPAM", "TRASH"].includes(folderId)
    readonly property list<string> headlines: [qsTr("Inbox Zero"), qsTr("You're All Caught Up"), qsTr("All Clear"), qsTr("Nothing Left to Do Here")]
    property int celebration: -1

    function celebrate() {
        if (!inbox)
            return
        celebration = (celebration + 1) % headlines.length
        if (Kirigami.Units.veryLongDuration > 0)
            art.play()
    }

    Kirigami.Action {
        id: snoozedAction
        text: qsTr("Show Snoozed")
        icon.name: "clock-symbolic"
        onTriggered: root.showSnoozed()
    }

    // The artwork is static until the parent reports a user-initiated ViewEmptied.
    component Entrance: SequentialAnimation {
        id: entrance
        property real progress: 1
        property int delay: 0
        property int length: 400
        property Connections trigger: Connections {
            target: art
            function onPlay() { entrance.restart() }
            function onVisibleChanged() {
                if (!art.visible) {
                    entrance.stop()
                    entrance.progress = 1
                }
            }
        }
        PropertyAction { target: entrance; property: "progress"; value: 0 }
        PauseAnimation { duration: Kirigami.Units.veryLongDuration * entrance.delay / 400 }
        NumberAnimation {
            target: entrance
            property: "progress"
            to: 1
            duration: Kirigami.Units.veryLongDuration * entrance.length / 400
            easing.type: Easing.BezierSpline
            easing.bezierCurve: [0.2, 0.8, 0.2, 1, 1, 1]
        }
    }

    Column {
        anchors.centerIn: parent
        width: Math.max(0, Math.min(340, parent.width - 4 * Kirigami.Units.largeSpacing))
        spacing: 12

        Item {
            id: art
            signal play()
            visible: root.inbox
            anchors.horizontalCenter: parent.horizontalCenter
            width: 120
            height: 100

            // The 96 × 80 drawing is shown at 120 × 100, as in the mockup.
            Item {
                width: 96
                height: 80
                scale: 1.25
                transformOrigin: Item.TopLeft

                Repeater {
                    model: [["#3daee9", 14, 20, -30], ["#27ae60", 26, 10, 25],
                            ["#f67400", 70, 12, -20], ["#926ac5", 76, 24, 40],
                            ["#e93a9a", 38, 6, 15], ["#fdbc4b", 60, 4, -35],
                            ["#3daee9", 82, 36, 10], ["#27ae60", 6, 36, -15]]
                    delegate: Item {
                        id: piece
                        required property var modelData
                        required property int index
                        x: modelData[1]
                        y: modelData[2]
                        width: 5
                        height: 2.4
                        rotation: modelData[3]
                        Entrance { id: fall; delay: piece.index * 7; length: 350 }
                        Rectangle {
                            width: parent.width
                            height: parent.height
                            radius: 1
                            color: piece.modelData[0]
                            opacity: fall.progress
                            y: -16 * (1 - opacity)
                            rotation: 140 * (1 - opacity)
                            antialiasing: true
                        }
                    }
                }

                Entrance { id: rise }
                Item {
                    anchors.fill: parent
                    opacity: rise.progress
                    transform: Translate { y: 14 * (1 - rise.progress) }

                    Entrance { id: sunrise; delay: 50 }
                    Item {
                        x: 48
                        y: 44 + 10 * (1 - sunrise.progress)
                        opacity: sunrise.progress
                        transform: Scale {
                            origin.y: -5.5
                            xScale: 0.7 + 0.3 * sunrise.progress
                            yScale: xScale
                        }
                        Rectangle {
                            anchors.centerIn: parent
                            width: 22
                            height: 22
                            radius: 11
                            color: "#fdbc4b"
                        }
                        Repeater {
                            model: 5
                            delegate: Rectangle {
                                id: ray
                                required property int index
                                x: -1
                                y: -23
                                width: 2
                                height: 7
                                radius: 1
                                color: "#fdbc4b"
                                transform: Rotation { origin.x: 1; origin.y: 23; angle: (ray.index - 2) * 30 }
                            }
                        }
                    }
                    Shape {
                        id: tray
                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer
                        // Tint the list's own View background, as the mockup does.
                        Kirigami.Theme.colorSet: Kirigami.Theme.View
                        Kirigami.Theme.inherit: false
                        readonly property color background: Kirigami.Theme.backgroundColor
                        ShapePath {
                            strokeColor: tray.Kirigami.Theme.highlightColor
                            strokeWidth: 1.5
                            joinStyle: ShapePath.RoundJoin
                            capStyle: ShapePath.RoundCap
                            fillColor: Qt.tint(tray.background, Qt.alpha(strokeColor, tray.background.hslLightness < 0.5 ? 0.18 : 0.12))
                            PathSvg { path: "M12 48h20l4 7h24l4-7h20v18a2 2 0 0 1-2 2H14a2 2 0 0 1-2-2z M12 48 21 34 M84 48 75 34" }
                        }
                    }
                }
            }
        }

        Kirigami.LoadingPlaceholder {
            id: pending
            visible: root.searching && root.searchState === "pending"
            width: parent.width
            determinate: false
            text: qsTr("Searching Gmail…")
        }
        ControlsImpl.IconImage {
            id: offlineIcon
            anchors.horizontalCenter: parent.horizontalCenter
            visible: root.searching && root.searchState === "offline"
            name: "network-offline-symbolic"
            sourceSize: Qt.size(width, height)
            fillMode: Image.PreserveAspectFit
            color: Kirigami.Theme.textColor
            opacity: 0.75
            width: 96
            height: 96
        }
        Kirigami.PlaceholderMessage {
            id: message
            visible: !pending.visible
            // The celebration's headline is 20 px, larger than other placeholders' titles (mockup screen 33).
            readonly property Item headline: Array.from(children).find(child => child instanceof Kirigami.Heading) ?? null
            Binding {
                target: message.headline
                when: root.inbox && message.headline
                property: "font.pixelSize"
                value: 20
            }
            width: parent.width
            type: root.inbox ? Kirigami.PlaceholderMessage.Actionable : Kirigami.PlaceholderMessage.Informational
            icon.name: root.inbox || offlineIcon.visible ? "" : root.searching ? "search-symbolic" : root.systemFolder ? "mail-folder-inbox-symbolic" : "tag-symbolic"
            icon.width: 96
            icon.height: 96
            text: {
                if (root.searching)
                    return root.searchState === "failed" ? qsTr("Could not search Gmail") : qsTr("No results")
                if (root.inbox)
                    return root.headlines[Math.max(0, root.celebration)]
                return root.systemFolder ? qsTr("No conversations in %1").arg(root.folderTitle) : qsTr("No conversations with this label")
            }
            explanation: {
                if (root.searching)
                    return root.searchState === "offline" ? qsTr("Offline, Layang searches only the mail on this computer. It searches Gmail too when you're back online.") : ""
                if (root.inbox || root.systemFolder)
                    return ""
                return qsTr("Apply the %1 label to a conversation and it shows up here.").arg(root.folderTitle)
            }
            helpfulAction: root.inbox && root.hasSnoozed ? snoozedAction : null
        }
    }
}
