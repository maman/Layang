// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Shapes

// The mockup's ring spinner: a faint highlight-coloured track with a rotating quarter arc.
QQC.BusyIndicator {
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
