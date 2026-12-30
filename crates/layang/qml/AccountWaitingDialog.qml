// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import QtQuick.Shapes

// Screen 16, Add Account: Waiting. No default button: the browser, Copy Link or Cancel.
OnboardingDialog {
    id: root

    property string url: ""
    property string heading: qsTr("Waiting for you to finish in the browser…")
    property string detail: qsTr("Come back here when the page says you can close the tab.")

    signal copyLink()
    signal cancelled()

    title: qsTr("Add Google Account")

    Item {
        implicitWidth: 0
        implicitHeight: waitContent.implicitHeight + 8 + 16

        ColumnLayout {
            id: waitContent
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 18
            anchors.rightMargin: 18
            anchors.topMargin: 8
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: 12
                spacing: 14

                WaitSpinner {
                    id: waitSpinner
                    running: true
                    thickness: 3
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: 36
                    Layout.alignment: Qt.AlignVCenter
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 0

                    QQC.Label {
                        Layout.fillWidth: true
                        text: root.heading
                        wrapMode: Text.Wrap
                        lineHeight: 1.06
                        color: root.textColor
                        font.pixelSize: 13
                        font.bold: true
                    }

                    QQC.Label {
                        Layout.fillWidth: true
                        text: root.detail
                        wrapMode: Text.Wrap
                        lineHeight: 1.06
                        color: root.secondary
                        font.pixelSize: 12
                    }
                }
            }

            QQC.Label {
                Layout.fillWidth: true
                Layout.bottomMargin: 2
                text: qsTr("Browser didn't open? Copy the link and paste it into any browser.")
                wrapMode: Text.Wrap
                lineHeight: 1.06
                color: root.textColor
                font.pixelSize: 12
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 2
                implicitHeight: 28
                radius: 4
                color: root.viewColor
                border.width: 1
                border.color: root.divider

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    spacing: 6

                    Kirigami.Icon {
                        source: "link"
                        color: root.secondary
                        Layout.preferredWidth: 16
                        Layout.preferredHeight: 16
                        Layout.alignment: Qt.AlignVCenter
                    }

                    QQC.Label {
                        Layout.fillWidth: true
                        text: root.url
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        color: root.secondary
                        font.pixelSize: 12
                    }
                }
            }
        }
    }

    footer: OnboardingFooter {
        OnboardingButton {
            text: qsTr("Copy Link")
            iconName: "link"
            enabled: root.url.length > 0
            onClicked: root.copyLink()
        }
        OnboardingButton {
            text: qsTr("Cancel")
            onClicked: root.cancelled()
        }
    }

    component WaitSpinner: QQC.BusyIndicator {
        id: indicator

        property real thickness: 3

        implicitWidth: 36
        implicitHeight: 36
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
