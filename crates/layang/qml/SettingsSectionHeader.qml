import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

QQC2.Label {
    id: root

    Layout.fillWidth: true
    font.bold: true
    font.pixelSize: 13
    color: Kirigami.Theme.disabledTextColor
    wrapMode: Text.Wrap
    topPadding: 16
    leftPadding: 4
    rightPadding: 4
    bottomPadding: 6
    Accessible.role: Accessible.Heading
}
