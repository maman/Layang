pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

/**
 * First-download progress header for the thread list (mockup screen 32).
 * Drop into the existing ThreadList header: the sidebar, list header and
 * placeholder rows stay the app's own components.
 */
QQC.Control {
    id: progress

    property int done: 0
    property int total: 0

    readonly property bool dark: palette.window.hslLightness < 0.5
    readonly property color secondary: palette.placeholderText
    readonly property color divider: Qt.alpha(palette.windowText, dark ? 0.13 : 0.16)

    function formatCount(value) {
        const n = Math.max(0, Math.round(Number(value) || 0));
        return String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    }

    implicitWidth: 360
    implicitHeight: content.implicitHeight + topPadding + bottomPadding + 1
    padding: 0
    leftPadding: 14
    rightPadding: 14
    topPadding: 10
    bottomPadding: 10
    Accessible.name: qsTr("Downloading recent mail, %1 of about %2").arg(formatCount(done)).arg(formatCount(total))

    background: Item {
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: progress.divider
        }
    }

    contentItem: ColumnLayout {
        id: content
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Spinner {
                running: true
                thickness: 2
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }

            QQC.Label {
                Layout.fillWidth: true
                text: qsTr("Downloading recent mail")
                color: progress.palette.windowText
                font.pixelSize: 12
                font.bold: true
                elide: Text.ElideRight
            }

            QQC.Label {
                text: qsTr("%1 of about %2").arg(progress.formatCount(progress.done)).arg(progress.formatCount(progress.total))
                color: progress.secondary
                font.pixelSize: 12
            }
        }

        QQC.ProgressBar {
            id: bar
            Layout.fillWidth: true
            Layout.topMargin: 6
            implicitHeight: 4
            padding: 0
            from: 0
            to: progress.total > 0 ? progress.total : 1
            value: Math.min(progress.done, progress.total > 0 ? progress.total : 0)

            background: Rectangle {
                implicitHeight: 4
                radius: 2
                color: Qt.tint(progress.palette.base, Qt.alpha(progress.palette.highlight, 0.22))
            }

            contentItem: Item {
                implicitHeight: 4
                Rectangle {
                    width: bar.visualPosition * parent.width
                    height: parent.height
                    radius: 2
                    color: progress.palette.highlight
                    visible: width > 0
                }
            }
        }

        QQC.Label {
            Layout.topMargin: 6
            Layout.fillWidth: true
            text: qsTr("Newest first. You can read and search what has arrived.")
            color: progress.secondary
            font.pixelSize: 12
            wrapMode: Text.Wrap
        }
    }

    component Spinner: QQC.BusyIndicator {
        id: indicator

        property real thickness: 2

        implicitWidth: 16
        implicitHeight: 16
        running: true

        contentItem: Item {
            Rectangle {
                anchors.fill: parent
                anchors.margins: indicator.thickness / 2
                radius: width / 2
                color: "transparent"
                border.width: indicator.thickness
                border.color: Qt.rgba(indicator.palette.highlight.r, indicator.palette.highlight.g, indicator.palette.highlight.b, 0.25)
            }

            Item {
                anchors.fill: parent

                Shape {
                    anchors.fill: parent
                    antialiasing: true
                    preferredRendererType: Shape.CurveRenderer

                    ShapePath {
                        strokeColor: indicator.palette.highlight
                        strokeWidth: indicator.thickness
                        fillColor: "transparent"
                        capStyle: ShapePath.RoundCap

                        PathAngleArc {
                            centerX: indicator.width / 2
                            centerY: indicator.height / 2
                            radiusX: indicator.width / 2 - indicator.thickness / 2
                            radiusY: indicator.height / 2 - indicator.thickness / 2
                            startAngle: -135
                            sweepAngle: 90
                        }
                    }
                }

                RotationAnimator on rotation {
                    from: 0
                    to: 360
                    duration: 1000
                    loops: Animation.Infinite
                    running: indicator.running
                }
            }
        }
    }
}
