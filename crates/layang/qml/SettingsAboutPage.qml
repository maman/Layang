import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

QQC2.ScrollView {
    id: page

    property var aboutData: ({})
    property string appIconSource: ""

    readonly property var fallbackLicenses: [
        { name: "GNU General Public License Version 2", spdx: "GPL-2.0-only" },
        { name: "GNU General Public License Version 3", spdx: "GPL-3.0-only" }
    ]
    readonly property string displayName: aboutData?.displayName ?? "Layang"
    readonly property string version: aboutData?.version ?? "0.1.0"
    readonly property string shortDescription: aboutData?.shortDescription ?? "Gmail for KDE Plasma."
    readonly property string copyrightStatement: aboutData?.copyrightStatement ?? ""
    readonly property string homepageUrl: aboutData?.homepage ?? "https://github.com/maman/Layang"
    readonly property string bugUrl: {
        const raw = aboutData?.bugAddress ?? "https://github.com/maman/Layang/issues"
        if (raw.length > 0 && raw.indexOf("@") >= 0 && raw.indexOf("://") < 0)
            return "mailto:" + raw
        return raw
    }
    readonly property string donateUrl: aboutData?.donateUrl ?? ""
    readonly property string desktopFileId: aboutData?.desktopFileName ?? "io.github.maman.Layang"
    readonly property string licenseStatement: {
        if (aboutData?.licenseStatement !== undefined && aboutData.licenseStatement.length > 0)
            return aboutData.licenseStatement
        const list = aboutData?.licenses ?? fallbackLicenses
        let names = []
        for (let i = 0; i < list.length; ++i)
            names.push(licenseLabel(list[i]))
        return names.join(" or ")
    }
    readonly property string componentsText: {
        if (aboutData?.componentsText !== undefined && aboutData.componentsText.length > 0)
            return aboutData.componentsText
        if (Array.isArray(aboutData?.components) && aboutData.components.length > 0) {
            let parts = []
            for (const component of aboutData.components) {
                if (typeof component === "string")
                    parts.push(component)
                else
                    parts.push((component.name ?? "") + (component.version ? " " + component.version : ""))
            }
            return parts.join(", ")
        }
        const info = String(Kirigami.Settings.information ?? "")
        const frameworkMatch = (/KDE Frameworks ([0-9.]+)/).exec(info)
        const qtMatch = (/Qt ([0-9.]+)/).exec(info)
        const frameworks = frameworkMatch ? frameworkMatch[1] : ""
        const qt = qtMatch ? qtMatch[1] : ""
        let parts = ["KDE Frameworks" + (frameworks ? " " + frameworks : ""), "Kirigami", "Kirigami Addons"]
        parts.push("Qt" + (qt ? " " + qt : ""))
        return parts.join(", ")
    }
    readonly property string packagingText: aboutData?.packagingText ?? ("App ID " + desktopFileId)
    readonly property string homepageDisplay: homepageUrl.replace(/^https?:\/\//, "").replace(/\/$/, "")
    readonly property string appIcon: appIconSource || (aboutData?.programLogo ?? "") || (aboutData?.programIconName ?? "") || Kirigami.Settings.applicationWindowIcon || "mail-client"
    readonly property bool narrow: width < 600
    readonly property color borderColor: Qt.alpha(Kirigami.Theme.textColor, Kirigami.Theme.backgroundColor.hslLightness > 0.5 ? 0.16 : 0.13)

    function licenseLabel(license) {
        if (!license)
            return ""
        const name = license.name ?? ""
        const spdx = license.spdx ?? ""
        const combined = name + " " + spdx
        if (/GPL.*(?:v?2|2\.0)/i.test(combined))
            return "GNU General Public License Version 2"
        if (/GPL.*(?:v?3|3\.0)/i.test(combined))
            return "GNU General Public License Version 3"
        return name || spdx
    }

    clip: true
    contentWidth: availableWidth
    contentHeight: contentRoot.height
    QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    background: Rectangle {
        color: Kirigami.Theme.backgroundColor
    }
    QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

    Item {
        id: contentRoot
        width: page.availableWidth
        height: column.implicitHeight + 4 + (page.narrow ? 14 : 18)

        ColumnLayout {
            id: column
            x: Math.round((parent.width - width) / 2)
            y: 4
            width: Math.min(parent.width - 2 * (page.narrow ? 10 : 18), 540)
            spacing: 0

            SettingsCard {
                Layout.topMargin: 14
                Item {
                    Layout.fillWidth: true
                    implicitHeight: headerRow.implicitHeight + 32

                    RowLayout {
                        id: headerRow
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 16

                        Kirigami.Icon {
                            source: page.appIcon
                            implicitWidth: 64
                            implicitHeight: 64
                            Layout.alignment: Qt.AlignVCenter
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: page.displayName
                                font.pixelSize: 20
                                font.bold: true
                                wrapMode: Text.Wrap
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: qsTr("Version %1").arg(page.version)
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                Layout.topMargin: 6
                                textFormat: Text.PlainText
                                text: page.shortDescription
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }
            }

            SettingsSectionHeader {
                text: qsTr("Copyright")
            }

            SettingsCard {
                FormCard.AbstractFormDelegate {
                    Layout.fillWidth: true
                    background: null
                    horizontalPadding: 14
                    verticalPadding: 10

                    contentItem: RowLayout {
                        spacing: 14

                        Kirigami.Icon {
                            source: "document-edit"
                            color: Kirigami.Theme.disabledTextColor
                            implicitWidth: 16
                            implicitHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            QQC2.Label {
                                Layout.fillWidth: true
                                visible: page.copyrightStatement.length > 0
                                textFormat: Text.PlainText
                                text: page.copyrightStatement
                                wrapMode: Text.Wrap
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                visible: page.licenseStatement.length > 0
                                textFormat: Text.PlainText
                                text: qsTr("License: %1").arg(page.licenseStatement)
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }
            }

            SettingsSectionHeader {
                text: qsTr("Links")
            }

            SettingsCard {
                LinkRow {
                    id: homepageRow
                    visible: page.homepageUrl.length > 0
                    iconName: "link"
                    title: qsTr("Homepage")
                    description: page.homepageDisplay
                    onClicked: Qt.openUrlExternally(page.homepageUrl)
                }

                FormCard.FormDelegateSeparator {
                    visible: homepageRow.visible
                }

                LinkRow {
                    id: bugRow
                    visible: page.bugUrl.length > 0
                    iconName: "help-about"
                    title: qsTr("Report a Bug")
                    onClicked: Qt.openUrlExternally(page.bugUrl)
                }

                FormCard.FormDelegateSeparator {
                    visible: bugRow.visible && donateRow.visible
                }

                LinkRow {
                    id: donateRow
                    visible: page.donateUrl.length > 0
                    iconName: "star-shape"
                    title: qsTr("Donate")
                    onClicked: Qt.openUrlExternally(page.donateUrl)
                }
            }

            SettingsSectionHeader {
                text: qsTr("Components")
            }

            SettingsCard {
                FormCard.AbstractFormDelegate {
                    Layout.fillWidth: true
                    background: null
                    horizontalPadding: 14
                    verticalPadding: 10

                    contentItem: RowLayout {
                        spacing: 14

                        Kirigami.Icon {
                            source: "configure"
                            color: Kirigami.Theme.disabledTextColor
                            implicitWidth: 16
                            implicitHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: page.componentsText
                                wrapMode: Text.Wrap
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: page.packagingText
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }
            }
        }
    }

    component LinkRow: FormCard.AbstractFormDelegate {
        id: linkRow

        property string iconName
        property string title
        property string description

        Layout.fillWidth: true
        background: null
        horizontalPadding: 14
        verticalPadding: 10

        contentItem: RowLayout {
            spacing: 14

            Kirigami.Icon {
                source: linkRow.iconName
                color: Kirigami.Theme.disabledTextColor
                implicitWidth: 16
                implicitHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                QQC2.Label {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    text: linkRow.title
                    wrapMode: Text.Wrap
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    visible: linkRow.description.length > 0
                    textFormat: Text.PlainText
                    text: linkRow.description
                    color: Kirigami.Theme.disabledTextColor
                    wrapMode: Text.Wrap
                }
            }
        }
    }
}
