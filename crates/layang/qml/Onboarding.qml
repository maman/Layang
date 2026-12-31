// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

/**
 * Layang account onboarding: first run (31), the Add Account explanation (15)
 * and the auth dialogs 16–19, each in its own Account*Dialog file.
 *
 * Place above the Main content and anchor it to fill the window. Dialog
 * states keep whatever base view is active, so the auth dialogs can sit over
 * the first-run welcome or over the mail window the parent is showing.
 */
Item {
    id: onboarding

    property string account: ""
    signal action(string name, var data)
    property var _data: ({})
    property string _base: ""
    property string _dialog: ""


    readonly property color windowColor: theme.palette.window
    readonly property color viewColor: theme.palette.base
    readonly property color textColor: theme.palette.windowText
    readonly property color buttonColor: theme.palette.button
    readonly property color secondary: theme.palette.placeholderText
    readonly property color highlightColor: theme.palette.highlight
    readonly property color negativeColor: Kirigami.Theme.negativeTextColor
    readonly property color positiveColor: Kirigami.Theme.positiveTextColor
    readonly property color neutralColor: Kirigami.Theme.neutralTextColor
    readonly property bool dark: windowColor.hslLightness < 0.5
    readonly property color divider: Qt.rgba(textColor.r, textColor.g, textColor.b, dark ? 0.13 : 0.16)
    readonly property color controlBorder: Qt.rgba(textColor.r, textColor.g, textColor.b, dark ? 0.22 : 0.28)
    readonly property color headerColor: Qt.tint(windowColor, Qt.alpha(textColor, 0.065))

    readonly property real wideDialogWidth: Math.max(300, Math.min(500, width - 24))
    readonly property real promptDialogWidth: Math.max(280, Math.min(440, width - 24))

    readonly property string _appIconSource: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCA0OCA0OCIgd2lkdGg9IjQ4IiBoZWlnaHQ9IjQ4Ij4KICA8dGl0bGU+TGF5YW5nPC90aXRsZT4KICA8ZGVmcz4KICAgIDxsaW5lYXJHcmFkaWVudCBpZD0iZmxhcCIgeDE9IjI0IiB5MT0iMTAiIHgyPSIyNCIgeTI9IjI3IiBncmFkaWVudFVuaXRzPSJ1c2VyU3BhY2VPblVzZSI+CiAgICAgIDxzdG9wIG9mZnNldD0iMCIgc3RvcC1jb2xvcj0iI2UzZjNmYiIvPgogICAgICA8c3RvcCBvZmZzZXQ9IjEiIHN0b3AtY29sb3I9IiNhOGQ4ZWYiLz4KICAgIDwvbGluZWFyR3JhZGllbnQ+CiAgICA8Y2xpcFBhdGggaWQ9ImVudiI+PHJlY3QgeD0iNCIgeT0iMTAiIHdpZHRoPSI0MCIgaGVpZ2h0PSIyOCIgcng9IjIuNSIvPjwvY2xpcFBhdGg+CiAgPC9kZWZzPgogIDxyZWN0IHg9IjQiIHk9IjExLjUiIHdpZHRoPSI0MCIgaGVpZ2h0PSIyOCIgcng9IjIuNSIgZmlsbD0iIzIzMjYyOSIgb3BhY2l0eT0iLjE0Ii8+CiAgPGcgY2xpcC1wYXRoPSJ1cmwoI2VudikiPgogICAgPHJlY3QgeD0iNCIgeT0iMTAiIHdpZHRoPSI0MCIgaGVpZ2h0PSIyOCIgZmlsbD0iIzFkOTlmMyIvPgogICAgPHBhdGggZD0iTTQgMzhMMjQgMjMgNDQgMzh6IiBmaWxsPSIjM2RhZWU5Ii8+CiAgICA8cGF0aCBkPSJNNCAxMEwyNCAyOC40IDQ0IDEweiIgZmlsbD0iIzEzNjQ5ZCIgb3BhY2l0eT0iLjMiLz4KICAgIDxwYXRoIGQ9Ik00IDEwTDI0IDI2LjUgNDQgMTB6IiBmaWxsPSJ1cmwoI2ZsYXApIi8+CiAgPC9nPgogIDxnIHRyYW5zZm9ybT0idHJhbnNsYXRlKDAgLjcpIiBmaWxsPSIjMjMyNjI5IiBvcGFjaXR5PSIuMTgiPjxjaXJjbGUgY3g9IjI0IiBjeT0iMjYuMiIgcj0iNC42Ii8+PGNpcmNsZSBjeD0iMjcuODIiIGN5PSIyNi45NyIgcj0iMi4wIi8+PGNpcmNsZSBjeD0iMjUuNzkiIGN5PSIyOS4zMiIgcj0iMi4zIi8+PGNpcmNsZSBjeD0iMjIuNjciIGN5PSIzMC4wOCIgcj0iMS44Ii8+PGNpcmNsZSBjeD0iMjAuODMiIGN5PSIyOC4xMSIgcj0iMi4yIi8+PGNpcmNsZSBjeD0iMjAuMjUiIGN5PSIyNC44MCIgcj0iMS45Ii8+PGNpcmNsZSBjeD0iMjIuNTYiIGN5PSIyMi45MCIgcj0iMi4zIi8+PGNpcmNsZSBjeD0iMjUuOTIiIGN5PSIyMi41OCIgcj0iMS43Ii8+PGNpcmNsZSBjeD0iMjcuMzYiIGN5PSIyNC40MyIgcj0iMi4wIi8+PC9nPgogIDxnIGZpbGw9IiNkYTQ0NTMiPjxjaXJjbGUgY3g9IjI0IiBjeT0iMjYuMiIgcj0iNC42Ii8+PGNpcmNsZSBjeD0iMjcuODIiIGN5PSIyNi45NyIgcj0iMi4wIi8+PGNpcmNsZSBjeD0iMjUuNzkiIGN5PSIyOS4zMiIgcj0iMi4zIi8+PGNpcmNsZSBjeD0iMjIuNjciIGN5PSIzMC4wOCIgcj0iMS44Ii8+PGNpcmNsZSBjeD0iMjAuODMiIGN5PSIyOC4xMSIgcj0iMi4yIi8+PGNpcmNsZSBjeD0iMjAuMjUiIGN5PSIyNC44MCIgcj0iMS45Ii8+PGNpcmNsZSBjeD0iMjIuNTYiIGN5PSIyMi45MCIgcj0iMi4zIi8+PGNpcmNsZSBjeD0iMjUuOTIiIGN5PSIyMi41OCIgcj0iMS43Ii8+PGNpcmNsZSBjeD0iMjcuMzYiIGN5PSIyNC40MyIgcj0iMi4wIi8+PC9nPgogIDxjaXJjbGUgY3g9IjI0IiBjeT0iMjYuMiIgcj0iMy40IiBmaWxsPSIjYzQzMDNmIiBzdHJva2U9IiNhZDI1MzQiIHN0cm9rZS13aWR0aD0iLjciLz4KICA8ZyB0cmFuc2Zvcm09InRyYW5zbGF0ZSgyMS41IDI3LjQpIHNjYWxlKC4wMDQgLS4wMDQpIHRyYW5zbGF0ZSgtNzggMCkiPgogICAgPHBhdGggZD0iTTI4MCAwUTE4NCA1IDEzMS4wIDQ3LjBRNzggODkgNzggMTczVjM0NFE3OCA1NDYgMjYyIDU0NlEzNjYgNTQ2IDQxNSA0NjlRNDY0IDU0NiA1NjcgNTQ2UTc0NSA1NDYgNzQ1IDM0OVYxOTBRNzQ1IDEyMiA4MTMgMTIySDg1NlE5MjUgMTIyIDkyNSAxOTBWMzQ0UTkyNSA1NDYgMTEyNCA1NDZRMTMyNiA1NDYgMTMyNiAzNDlWMEgxMTk1VjM1MFExMTk1IDQyNiAxMTI2IDQyNlExMDU2IDQyNiAxMDU2IDM0N1YxOTJRMTA1NiAwIDg1MiAwSDgxOFE2MTQgMCA2MTQgMTkyVjM1MFE2MTQgNDI2IDU0NyA0MjZRNDc5IDQyNiA0NzkgMzQ3VjBIMzQ5VjM1MFEzNDkgNDI2IDI3OSA0MjZRMjA5IDQyNiAyMDkgMzQ3VjE3OFEyMDkgMTA1IDI5OSA5M1oiIGZpbGw9IiNmMGEzYWIiIG9wYWNpdHk9Ii41NSIgdHJhbnNmb3JtPSJ0cmFuc2xhdGUoMCAtNDUpIi8+CiAgICA8cGF0aCBkPSJNMjgwIDBRMTg0IDUgMTMxLjAgNDcuMFE3OCA4OSA3OCAxNzNWMzQ0UTc4IDU0NiAyNjIgNTQ2UTM2NiA1NDYgNDE1IDQ2OVE0NjQgNTQ2IDU2NyA1NDZRNzQ1IDU0NiA3NDUgMzQ5VjE5MFE3NDUgMTIyIDgxMyAxMjJIODU2UTkyNSAxMjIgOTI1IDE5MFYzNDRROTI1IDU0NiAxMTI0IDU0NlExMzI2IDU0NiAxMzI2IDM0OVYwSDExOTVWMzUwUTExOTUgNDI2IDExMjYgNDI2UTEwNTYgNDI2IDEwNTYgMzQ3VjE5MlExMDU2IDAgODUyIDBIODE4UTYxNCAwIDYxNCAxOTJWMzUwUTYxNCA0MjYgNTQ3IDQyNlE0NzkgNDI2IDQ3OSAzNDdWMEgzNDlWMzUwUTM0OSA0MjYgMjc5IDQyNlEyMDkgNDI2IDIwOSAzNDdWMTc4UTIwOSAxMDUgMjk5IDkzWiIgZmlsbD0iIzhlMWIyOCIvPgogIDwvZz4KICA8cGF0aCBkPSJNMjEuNiAyNC4yYTIuOCAyLjggMCAwIDEgMS44LTEiIGZpbGw9Im5vbmUiIHN0cm9rZT0iI2YwYTNhYiIgc3Ryb2tlLXdpZHRoPSIuOCIgc3Ryb2tlLWxpbmVjYXA9InJvdW5kIi8+Cjwvc3ZnPgo="

    readonly property string waitUrl: _data && _data.url !== undefined && _data.url !== null ? String(_data.url) : ""
    readonly property string waitTitle: _data && _data.title !== undefined && String(_data.title) !== "" ? String(_data.title) : qsTr("Add Google Account")
    readonly property string waitHeading: _data && _data.heading !== undefined ? String(_data.heading) : qsTr("Waiting for you to finish in the browser…")
    readonly property string waitDetail: _data && _data.detail !== undefined ? String(_data.detail) : qsTr("Come back here when the page says you can close the tab.")
    readonly property var _person: _accountInfo(_data, account)

    function _copyObject(data, name) {
        if (data && typeof data === "object")
            return Object.assign({}, data);
        if (typeof data === "string") {
            if (name === "waiting" || name === "addWait")
                return { url: data };
            return { email: data };
        }
        return ({});
    }

    function open(name, data) {
        const value = _copyObject(data, name);
        switch (name) {
        case "firstRun":
        case "welcome":
            _dialog = "";
            _base = "firstRun";
            _data = ({});
            break;
        case "mail":
        case "hide":
            _dialog = "";
            _base = "";
            _data = ({});
            break;
        case "dismiss":
        case "closeDialog":
            _dialog = "";
            _data = ({});
            break;
        case "addAccount":
        case "add":
            _dialog = "addAccount";
            _data = value;
            break;
        case "waiting":
        case "addWait":
            _dialog = "waiting";
            _data = value;
            break;
        case "denied":
        case "addDenied":
            _dialog = "denied";
            _data = value;
            break;
        case "reauth":
            _dialog = "reauth";
            _data = value;
            break;
        case "removeAccount":
        case "remove-account":
            _dialog = "removeAccount";
            _data = value;
            break;
        default:
            console.warn("Onboarding.open: unknown state", name);
        }
    }

    function _initials(name) {
        const parts = String(name || "").trim().split(/\s+/).filter(Boolean);
        if (parts.length === 0)
            return "?";
        if (parts.length === 1)
            return parts[0].slice(0, 2).toUpperCase();
        return String(parts[0][0] + parts[1][0]).toUpperCase();
    }

    function _avatarColor(value) {
        const colors = ["#e93a9a", "#e93d58", "#e9643a", "#ef973c", "#3dd425",
                        "#00d485", "#00d3b8", "#3daee9", "#b875dc", "#926ac5"];
        let sum = 0;
        for (const character of String(value || ""))
            sum += character.codePointAt(0);
        return colors[sum % colors.length];
    }

    function _accountInfo(data, fallback) {
        let source = {};
        if (data && typeof data === "object") {
            if (data.account && typeof data.account === "object")
                source = Object.assign({}, data, data.account);
            else
                source = data;
        } else if (typeof data === "string") {
            source = { email: data };
        }
        const fallbackAccount = String(fallback || "");
        const email = source.email !== undefined && source.email !== null
            ? String(source.email) : fallbackAccount;
        let name = source.name !== undefined && source.name !== null ? String(source.name) : "";
        if (!name)
            name = email || fallbackAccount || qsTr("your account");
        let kind = "";
        if (source.kind !== undefined && source.kind !== null)
            kind = String(source.kind);
        else if (source.label !== undefined && source.label !== null)
            kind = String(source.label);
        let color = source.color !== undefined && source.color !== null ? String(source.color) : "";
        if (!color)
            color = _avatarColor(name || email);
        const initials = source.initials ? String(source.initials) : _initials(name);
        return { name: name, email: email, kind: kind, color: color, initials: initials };
    }

    function _dismiss(dialogName) {
        if (_dialog === dialogName)
            _dialog = "";
        const person = _accountInfo(_data, account);
        action("dismiss", { dialog: dialogName, name: person.name, email: person.email });
    }

    function _closed(dialogName, cancelAuth) {
        if (_dialog !== dialogName)
            return;
        if (cancelAuth) {
            const url = waitUrl;
            _dialog = "";
            action("cancelAuth", { url: url });
            return;
        }
        _dismiss(dialogName);
    }

    function _cancelAuth() {
        if (_dialog !== "waiting")
            return;
        const url = waitUrl;
        _dialog = "";
        action("cancelAuth", { url: url });
    }

    function _signInAgain() {
        const person = _accountInfo(_data, account);
        action("signInAgain", { name: person.name, email: person.email });
    }

    function _confirmRemove() {
        const person = _accountInfo(_data, account);
        _dialog = "";
        action("removeAccount", { name: person.name, email: person.email });
    }

    function _copyLink() {
        if (waitUrl.length === 0)
            return;
        clipboard.text = waitUrl;
        clipboard.selectAll();
        clipboard.copy();
    }

    QQC.Control {
        id: theme
        visible: false
        width: 0
        height: 0
    }

    TextEdit {
        id: clipboard
        visible: false
        width: 1
        height: 1
        text: onboarding.waitUrl
    }

    Item {
        id: firstRunView
        anchors.fill: parent
        visible: onboarding._base === "firstRun"

        onVisibleChanged: {
            if (visible)
                Qt.callLater(() => firstRunFocus.forceActiveFocus());
        }

        Item {
            id: firstRunFocus
            focus: true
            width: 0
            height: 0
            onVisibleChanged: if (visible) Qt.callLater(() => forceActiveFocus())
        }

        Rectangle {
            anchors.fill: parent
            color: onboarding.viewColor
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            onWheel: wheel => wheel.accepted = true
        }

        Rectangle {
            id: firstRunHeader
            width: parent.width
            height: 44
            color: onboarding.headerColor

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: onboarding.divider
            }

            IconButton {
                x: 6
                anchors.verticalCenter: parent.verticalCenter
                iconName: "application-menu"
                accessibleName: qsTr("Main menu")
                onClicked: onboarding.action("menu", {})
            }
        }

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: firstRunHeader.bottom
            anchors.bottom: parent.bottom

            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 360)
                icon.name: "mail-message-symbolic"
                icon.width: 64
                icon.height: 64
                text: qsTr("Welcome to Layang")
                explanation: qsTr("Add a Google account to read, send and organize your Gmail here. You can add more accounts later.")
                helpfulAction: Kirigami.Action {
                    text: qsTr("Add Google Account")
                    icon.name: "list-add"
                    onTriggered: onboarding.open("addAccount")
                }
            }
        }
    }

    OnboardingDialog {
        id: addAccountDialog
        visible: onboarding._dialog === "addAccount"
        title: qsTr("Add Google Account")
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onOpened: addPrimary.forceActiveFocus()
        onClosed: onboarding._closed("addAccount", false)

        Item {
            implicitWidth: 0
            implicitHeight: addContent.implicitHeight + 9 + 16

            ColumnLayout {
                id: addContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                anchors.topMargin: 9
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 14
                    spacing: 14

                    Image {
                        source: onboarding._appIconSource
                        sourceSize.width: 96
                        sourceSize.height: 96
                        Layout.preferredWidth: 48
                        Layout.preferredHeight: 48
                        Layout.alignment: Qt.AlignVCenter
                        fillMode: Image.PreserveAspectFit
                        smooth: true
                    }

                    QQC.Label {
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        text: qsTr("Layang opens Google's sign-in page in your browser. Nothing is typed into Layang itself.")
                        wrapMode: Text.Wrap
                        lineHeight: 1.06
                        color: onboarding.textColor
                        font.pixelSize: 13
                    }
                }

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 8
                    text: qsTr("Google will ask you to let Layang:")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 13
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 10
                    spacing: 7

                    Repeater {
                        model: [
                            qsTr("Read, send, label and archive your email"),
                            qsTr("Manage your Gmail filters and signatures"),
                            qsTr("See your contacts, for photos and address suggestions"),
                            qsTr("See and answer your calendar invitations"),
                            qsTr("See your name, email address and profile picture")
                        ]

                        RowLayout {
                            id: bulletRow
                            required property string modelData
                            Layout.fillWidth: true
                            spacing: 10

                            CheckMark {
                                color: onboarding.highlightColor
                                Layout.preferredWidth: 16
                                Layout.preferredHeight: 16
                                Layout.alignment: Qt.AlignTop
                            }

                            QQC.Label {
                                Layout.fillWidth: true
                                text: bulletRow.modelData
                                wrapMode: Text.Wrap
                                lineHeight: 1.06
                                color: onboarding.textColor
                                font.pixelSize: 13
                            }
                        }
                    }
                }

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 8
                    textFormat: Text.StyledText
                    text: qsTr("Google will first say it <b>hasn't verified this app</b>. That's expected for Layang: choose <b>Advanced</b>, then <b>Go to Layang (unsafe)</b>.")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 12
                }

                QQC.Label {
                    Layout.fillWidth: true
                    text: qsTr("Layang never sees your password. The sign-in is kept in the system keyring, and you can remove Layang's access at any time in your Google Account.")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.secondary
                    font.pixelSize: 12
                }
            }
        }

        footer: OnboardingFooter {
            OnboardingButton {
                id: addPrimary
                text: qsTr("Continue in Browser")
                primary: true
                onClicked: onboarding.action("continueInBrowser", {})
            }
            OnboardingButton {
                text: qsTr("Cancel")
                onClicked: onboarding._dismiss("addAccount")
            }
        }
    }

    AccountWaitingDialog {
        visible: onboarding._dialog === "waiting"
        title: onboarding.waitTitle
        heading: onboarding.waitHeading
        detail: onboarding.waitDetail
        url: onboarding.waitUrl
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onClosed: onboarding._closed("waiting", true)
        onCopyLink: onboarding._copyLink()
        onCancelled: onboarding._cancelAuth()
    }
    AccountDeniedDialog {
        visible: onboarding._dialog === "denied"
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onClosed: onboarding._closed("denied", false)
        onTryAgain: onboarding.action("retryAuth", {})
        onDismissed: onboarding._dismiss("denied")
    }
    AccountReauthDialog {
        visible: onboarding._dialog === "reauth"
        person: onboarding._person
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onClosed: onboarding._closed("reauth", false)
        onSignIn: onboarding._signInAgain()
        onDismissed: onboarding._dismiss("reauth")
    }
    AccountRemoveDialog {
        visible: onboarding._dialog === "removeAccount"
        person: onboarding._person
        preferredWidth: onboarding.promptDialogWidth
        maximumWidth: onboarding.promptDialogWidth
        onClosed: onboarding._closed("removeAccount", false)
        onRemoveConfirmed: onboarding._confirmRemove()
        onDismissed: onboarding._dismiss("removeAccount")
    }
    component IconButton: QQC.AbstractButton {
        id: button

        property string iconName: ""
        property string accessibleName: ""
        property int iconSize: 16

        implicitWidth: 30
        implicitHeight: 30
        hoverEnabled: true
        focusPolicy: Qt.StrongFocus
        Accessible.name: accessibleName

        background: Rectangle {
            radius: 5
            color: button.pressed
                ? Qt.alpha(button.palette.highlight, 0.24)
                : button.hovered || button.visualFocus
                    ? Qt.alpha(button.palette.highlight, 0.14)
                    : "transparent"
            border.width: button.hovered || button.visualFocus ? 1 : 0
            border.color: Qt.alpha(button.palette.highlight, 0.55)
        }

        contentItem: Item {
            Kirigami.Icon {
                anchors.centerIn: parent
                width: button.iconSize
                height: button.iconSize
                source: button.iconName
                color: button.palette.windowText
            }
        }
    }

    component CheckMark: Item {
        id: mark

        property color color: Kirigami.Theme.highlightColor

        implicitWidth: 16
        implicitHeight: 16

        Shape {
            anchors.fill: parent
            antialiasing: true
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeColor: mark.color
                strokeWidth: 1.5
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap

                PathSvg {
                    path: "M3 8.5 L6 11.5 L13 4.5"
                }
            }
        }
    }
}
