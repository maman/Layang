#include "shell.h"
#include "layang/src/gmail/desktop.cxxqt.h"

#include <QApplication>
#include <QBuffer>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWebEngineProfile>
#include <QWebEngineUrlRequestInterceptor>
#include <QWebEngineUrlRequestJob>
#include <QWebEngineUrlScheme>
#include <QWebEngineUrlSchemeHandler>
#include <QtWebEngineQuick/qtwebenginequickglobal.h>

namespace {
// A mail body must not be able to load trackers, local files or another document.
class MailOnly final : public QWebEngineUrlRequestInterceptor {
    void interceptRequest(QWebEngineUrlRequestInfo &info) override {
        info.block(info.resourceType() != QWebEngineUrlRequestInfo::ResourceTypeMainFrame
                   || info.requestUrl().scheme() != "mail" || info.requestMethod() != "GET");
    }
};

class BodyHandler final : public QWebEngineUrlSchemeHandler {
public:
    explicit BodyHandler(Mailbox &mailbox) : mailbox(mailbox) {}

    void requestStarted(QWebEngineUrlRequestJob *job) override {
        const QString body = mailbox.document(job->requestUrl().toString());
        if (body.isNull()) {
            job->fail(QWebEngineUrlRequestJob::UrlNotFound);
            return;
        }
        auto *buffer = new QBuffer(job);
        buffer->setData(QByteArrayLiteral(R"(<!doctype html><meta charset="utf-8">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
            <style>body {font: 15px/1.55 sans-serif; margin: 8px 14px; color:#232629; overflow-wrap:anywhere}
            pre {white-space:pre-wrap; font:inherit} a {color:#126496}</style><body>)") + body.toUtf8());
        buffer->open(QIODevice::ReadOnly);
        job->reply("text/html", buffer);
    }
private:
    Mailbox &mailbox;
};
}

int runLayang() {
    QWebEngineUrlScheme scheme("mail");
    scheme.setSyntax(QWebEngineUrlScheme::Syntax::Host);
    scheme.setFlags(QWebEngineUrlScheme::LocalScheme | QWebEngineUrlScheme::NoAccessAllowed);
    QWebEngineUrlScheme::registerScheme(scheme);
    QtWebEngineQuick::initialize();
    int argc = 1;
    char name[] = "layang";
    char *argv[] = {name, nullptr};
    QApplication app(argc, argv);
    app.setDesktopFileName("io.github.maman.Layang");
    app.setApplicationDisplayName("Layang");
    if (!QIcon::hasThemeIcon("mail-folder-inbox")) QIcon::setThemeName("breeze");
    app.setWindowIcon(QIcon::fromTheme("mail-client"));

    Mailbox mailbox;
    MailOnly filter;
    BodyHandler handler(mailbox);
    QQuickWebEngineProfile profile;
    profile.setOffTheRecord(true);
    profile.setHttpCacheType(QQuickWebEngineProfile::NoCache);
    profile.setUrlRequestInterceptor(&filter);
    profile.installUrlSchemeHandler("mail", &handler);
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("mailbox", &mailbox);
    engine.rootContext()->setContextProperty("mailProfile", &profile);
    engine.load(QUrl("qrc:/qml/Main.qml"));
    return engine.rootObjects().isEmpty() ? 1 : app.exec();
}
