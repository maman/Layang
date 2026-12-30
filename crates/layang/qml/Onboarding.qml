pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami
import org.kde.kirigami.dialogs as KDialogs
import org.kde.kirigami.primitives as KirigamiPrimitives

/**
 * Layang account onboarding and auth dialogs (mockup screens 15-19 and 31).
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

    visible: _base !== "" || _dialog !== ""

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
    readonly property string _warningNeutralSource: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgd2lkdGg9IjE2IiBoZWlnaHQ9IjE2Ij4KICA8cGF0aCBkPSJNOCAxLjUgMTUgMTRIMXpNOCA2djRNOCAxMS41di41IiBmaWxsPSJub25lIiBzdHJva2U9IiNmNjc0MDAiIHN0cm9rZS13aWR0aD0iMS4yNSIgc3Ryb2tlLWxpbmVjYXA9InJvdW5kIiBzdHJva2UtbGluZWpvaW49InJvdW5kIi8+Cjwvc3ZnPgo="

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
        return (parts[0][0] + parts[1][0]).toUpperCase();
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
        return { name: name, email: email, kind: kind, color: color, initials: _initials(name) };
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
                visible: onboarding._dialog === ""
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

        footer: DialogFooter {
            ActionButton {
                id: addPrimary
                text: qsTr("Continue in Browser")
                primary: true
                onClicked: onboarding.action("continueInBrowser", {})
            }
            ActionButton {
                text: qsTr("Cancel")
                onClicked: onboarding._dismiss("addAccount")
            }
        }
    }

    OnboardingDialog {
        id: waitingDialog
        visible: onboarding._dialog === "waiting"
        title: onboarding.waitTitle
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onClosed: onboarding._closed("waiting", true)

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

                    Spinner {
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
                            text: onboarding.waitHeading
                            wrapMode: Text.Wrap
                            lineHeight: 1.06
                            color: onboarding.textColor
                            font.pixelSize: 13
                            font.bold: true
                        }

                        QQC.Label {
                            Layout.fillWidth: true
                            text: onboarding.waitDetail
                            wrapMode: Text.Wrap
                            lineHeight: 1.06
                            color: onboarding.secondary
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
                    color: onboarding.textColor
                    font.pixelSize: 12
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.topMargin: 2
                    implicitHeight: 28
                    radius: 4
                    color: onboarding.viewColor
                    border.width: 1
                    border.color: onboarding.divider

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 6

                        Kirigami.Icon {
                            source: "link"
                            color: onboarding.secondary
                            Layout.preferredWidth: 16
                            Layout.preferredHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                        }

                        QQC.Label {
                            Layout.fillWidth: true
                            text: onboarding.waitUrl
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            color: onboarding.secondary
                            font.pixelSize: 12
                        }
                    }
                }
            }
        }

        footer: DialogFooter {
            ActionButton {
                text: qsTr("Copy Link")
                iconName: "link"
                enabled: onboarding.waitUrl.length > 0
                onClicked: onboarding._copyLink()
            }
            ActionButton {
                text: qsTr("Cancel")
                onClicked: onboarding._cancelAuth()
            }
        }
    }

    OnboardingDialog {
        id: deniedDialog
        visible: onboarding._dialog === "denied"
        title: qsTr("Gmail Access Not Granted")
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onOpened: deniedPrimary.forceActiveFocus()
        onClosed: onboarding._closed("denied", false)

        Item {
            implicitWidth: 0
            implicitHeight: deniedContent.implicitHeight + 9 + 16

            ColumnLayout {
                id: deniedContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                anchors.topMargin: 9
                spacing: 0

                Kirigami.InlineMessage {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    Layout.leftMargin: 8
                    Layout.rightMargin: 8
                    visible: true
                    type: Kirigami.MessageType.Error
                    icon.source: Qt.resolvedUrl("OnboardingWarningIcon.svg")
                    icon.color: onboarding.negativeColor
                    topPadding: 7
                    bottomPadding: 7
                    text: qsTr("You signed in, but the box that lets Layang use your Gmail was not ticked. Layang can't work without it.")
                }

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.topMargin: 12
                    Layout.bottomMargin: 5
                    text: qsTr("On Google's page, tick this box before you press Continue:")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 12
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: Math.max(35, deniedCheckRow.implicitHeight + 16)
                    radius: 4
                    color: onboarding.viewColor
                    border.width: 1
                    border.color: onboarding.divider

                    RowLayout {
                        id: deniedCheckRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        spacing: 10

                        Rectangle {
                            Layout.preferredWidth: 16
                            Layout.preferredHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                            radius: 3
                            color: onboarding.viewColor
                            border.width: 1
                            border.color: onboarding.controlBorder
                        }

                        QQC.Label {
                            Layout.fillWidth: true
                            text: qsTr("Read, compose and send emails from your Gmail account")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            maximumLineCount: 2
                            wrapMode: Text.Wrap
                            lineHeight: 1.06
                            color: onboarding.textColor
                            font.pixelSize: 13
                        }

                        Kirigami.Icon {
                            source: "go-previous"
                            color: onboarding.negativeColor
                            Layout.preferredWidth: 16
                            Layout.preferredHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                        }
                    }
                }
            }
        }

        footer: DialogFooter {
            ActionButton {
                id: deniedPrimary
                text: qsTr("Try Again")
                primary: true
                onClicked: onboarding.action("retryAuth", {})
            }
            ActionButton {
                text: qsTr("Cancel")
                onClicked: onboarding._dismiss("denied")
            }
        }
    }

    OnboardingDialog {
        id: reauthDialog
        visible: onboarding._dialog === "reauth"
        title: qsTr("Sign In to %1 Again").arg(onboarding._person.name)
        preferredWidth: onboarding.wideDialogWidth
        maximumWidth: onboarding.wideDialogWidth
        onOpened: reauthPrimary.forceActiveFocus()
        onClosed: onboarding._closed("reauth", false)

        Item {
            implicitWidth: 0
            implicitHeight: reauthContent.implicitHeight + 4 + 14

            ColumnLayout {
                id: reauthContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                anchors.topMargin: 4
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 14
                    spacing: 14

                    Rectangle {
                        Layout.preferredWidth: 38
                        Layout.preferredHeight: 38
                        Layout.alignment: Qt.AlignVCenter
                        radius: 19
                        color: onboarding._person.color

                        QQC.Label {
                            anchors.centerIn: parent
                            text: onboarding._person.initials
                            color: "#ffffff"
                            font.pixelSize: 14
                            font.bold: true
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        spacing: 0

                        QQC.Label {
                            Layout.fillWidth: true
                            text: onboarding._person.name
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            lineHeight: 1.06
                            color: onboarding.textColor
                            font.pixelSize: 13
                            font.bold: true
                        }

                        QQC.Label {
                            Layout.fillWidth: true
                            text: onboarding._person.email + (onboarding._person.kind.length > 0 ? " · " + onboarding._person.kind : "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            lineHeight: 1.06
                            color: onboarding.secondary
                            font.pixelSize: 12
                        }
                    }
                }

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 10
                    text: qsTr("Google ended this sign-in. That happens after a password change, or when your organization's admin asks for it.")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 13
                }

                QQC.Label {
                    Layout.fillWidth: true
                    text: qsTr("Mail you already downloaded stays readable. New mail and your changes wait until you sign in.")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 13
                }
            }
        }

        footer: DialogFooter {
            ActionButton {
                id: reauthPrimary
                text: qsTr("Sign In with Browser")
                primary: true
                onClicked: onboarding._signInAgain()
            }
            ActionButton {
                text: qsTr("Later")
                onClicked: onboarding._dismiss("reauth")
            }
        }
    }

    Kirigami.PromptDialog {
        id: removeDialog
        visible: onboarding._dialog === "removeAccount"
        dialogType: Kirigami.PromptDialog.Warning
        showCloseButton: false
        title: ""
        subtitle: ""
        iconName: ""
        preferredWidth: onboarding.promptDialogWidth
        maximumWidth: onboarding.promptDialogWidth
        contentPadding: 0
        contentTopPadding: 2
        contentBottomPadding: 12
        contentLeftPadding: 22
        contentRightPadding: 22
        onClosed: onboarding._closed("removeAccount", false)

        background: KirigamiPrimitives.ShadowedRectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
            radius: 7
            shadow.size: 18
            shadow.color: Qt.rgba(0, 0, 0, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.5 : 0.24)
            shadow.yOffset: 5
            border.width: 1
            border.color: {
                const c = Kirigami.Theme.textColor;
                return Qt.rgba(c.r, c.g, c.b, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.22 : 0.28);
            }
        }

        QQC.Overlay.modal: Rectangle {
            color: Qt.rgba(0, 0, 0, 0.42)
        }

        header: Item {
            implicitWidth: removeHeading.implicitWidth
            implicitHeight: removeHeading.implicitHeight + 19 + 4

            RowLayout {
                id: removeHeading
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: 22
                anchors.rightMargin: 18
                anchors.topMargin: 19
                spacing: 8

                Image {
                    source: onboarding._warningNeutralSource
                    sourceSize.width: 44
                    sourceSize.height: 44
                    Layout.preferredWidth: 22
                    Layout.preferredHeight: 22
                    Layout.alignment: Qt.AlignVCenter
                    fillMode: Image.PreserveAspectFit
                    smooth: true
                }

                Kirigami.Heading {
                    Layout.fillWidth: true
                    text: qsTr("Remove %1?").arg(onboarding._person.name)
                    wrapMode: Text.WordWrap
                    level: 2
                }
            }
        }

        Item {
            implicitWidth: 0
            implicitHeight: removeContent.implicitHeight
            Layout.fillWidth: true
            Layout.preferredWidth: 0

            ColumnLayout {
                id: removeContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                spacing: 8

                QQC.Label {
                    Layout.fillWidth: true
                    text: qsTr("Mail downloaded to this computer for %1 is deleted.").arg(onboarding._person.email || onboarding._person.name)
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 13
                }

                QQC.Label {
                    Layout.fillWidth: true
                    textFormat: Text.StyledText
                    text: qsTr("<b>Your mail stays in Gmail.</b> You can add the account again at any time.")
                    wrapMode: Text.Wrap
                    lineHeight: 1.06
                    color: onboarding.textColor
                    font.pixelSize: 13
                }
            }
        }

        footer: DialogFooter {
            separator: false
            topPadding: 4
            bottomPadding: 11
            ActionButton {
                text: qsTr("Remove Account")
                iconName: "edit-delete"
                onClicked: onboarding._confirmRemove()
            }
            ActionButton {
                text: qsTr("Cancel")
                onClicked: onboarding._dismiss("removeAccount")
            }
        }
    }

    component ActionButton: QQC.Button {
        id: button

        property bool primary: false
        property string iconName: ""

        implicitWidth: Math.max(60, implicitContentWidth + leftPadding + rightPadding)
        implicitHeight: 30
        leftPadding: 10
        rightPadding: 10
        topPadding: 0
        bottomPadding: 0
        padding: 0
        focusPolicy: Qt.StrongFocus
        hoverEnabled: true
        font.pixelSize: 13
        Accessible.name: text

        background: Rectangle {
            radius: 5
            color: {
                if (button.pressed)
                    return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, 0.30));
                if (button.hovered)
                    return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, button.primary ? 0.28 : 0.14));
                if (button.primary)
                    return Qt.tint(button.palette.button, Qt.alpha(button.palette.highlight, 0.22));
                return button.palette.button;
            }
            border.width: 1
            border.color: {
                if (button.primary || button.visualFocus)
                    return button.palette.highlight;
                const c = button.palette.windowText;
                return Qt.rgba(c.r, c.g, c.b, button.palette.window.hslLightness < 0.5 ? 0.22 : 0.28);
            }
            opacity: button.enabled ? 1 : 0.45
        }

        contentItem: RowLayout {
            spacing: 6

            Kirigami.Icon {
                visible: button.iconName !== ""
                source: button.iconName
                color: button.palette.buttonText
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                Layout.alignment: Qt.AlignVCenter
            }

            QQC.Label {
                text: button.text
                color: button.palette.buttonText
                font: button.font
            }
        }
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

    component DialogFooter: QQC.Control {
        id: footer

        property bool separator: true
        default property alias buttons: row.data

        leftPadding: 12
        rightPadding: 12
        topPadding: 10
        bottomPadding: 10
        padding: 0
        implicitWidth: row.implicitWidth + leftPadding + rightPadding
        implicitHeight: row.implicitHeight + topPadding + bottomPadding + (separator ? 1 : 0)

        background: Item {
            Rectangle {
                visible: footer.separator
                anchors.top: parent.top
                width: parent.width
                height: 1
                color: {
                    const c = footer.palette.windowText;
                    return Qt.rgba(c.r, c.g, c.b, footer.palette.window.hslLightness < 0.5 ? 0.13 : 0.16);
                }
            }
        }

        contentItem: RowLayout {
            id: row
            spacing: 6

            Item {
                Layout.fillWidth: true
            }
        }
    }

    component OnboardingDialog: Kirigami.Dialog {
        id: dialog

        padding: 0

        header: KDialogs.DialogHeader {
            dialog: dialog
            leftPadding: 19
            rightPadding: 10
            topPadding: 13
            bottomPadding: 9

            contentItem: RowLayout {
                spacing: 4

                QQC.Label {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: dialog.title
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Kirigami.Theme.textColor
                    font.pointSize: 12.5
                }

                QQC.ToolButton {
                    Layout.alignment: Qt.AlignRight | Qt.AlignTop
                    implicitWidth: 26
                    implicitHeight: 26
                    padding: 0
                    icon.name: hovered ? "window-close" : "window-close-symbolic"
                    display: QQC.AbstractButton.IconOnly
                    visible: dialog.showCloseButton
                    Accessible.name: qsTr("Close")
                    onClicked: dialog.reject()
                }
            }
        }

        background: KirigamiPrimitives.ShadowedRectangle {
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
            radius: 7
            shadow.size: 18
            shadow.color: Qt.rgba(0, 0, 0, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.5 : 0.24)
            shadow.yOffset: 5
            border.width: 1
            border.color: {
                const c = Kirigami.Theme.textColor;
                return Qt.rgba(c.r, c.g, c.b, Kirigami.Theme.backgroundColor.hslLightness < 0.5 ? 0.22 : 0.28);
            }
        }

        QQC.Overlay.modal: Rectangle {
            color: Qt.rgba(0, 0, 0, 0.42)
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

    component Spinner: QQC.BusyIndicator {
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
