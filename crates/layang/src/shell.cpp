// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

#include "shell.h"
#include "contactphotos.h"
#include "layang/src/gmail/desktop.cxxqt.h"
#include "layang/src/gmail/settings.cxxqt.h"

#include <kaboutdata.h>
#include <kstandardshortcut.h>
#include <QApplication>
#include <QBuffer>
#include <QIcon>
#include <QKeyEvent>
#include <QTimeZone>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWebEngineProfile>
#include <QRegularExpression>
#include <QUrlQuery>
#include <QWebEngineUrlRequestInterceptor>
#include <QWebEngineUrlRequestJob>
#include <QWebEngineUrlScheme>
#include <QWebEngineUrlSchemeHandler>
#include <QtWebEngineQuick/qtwebenginequickglobal.h>

QString localZone() {
    return QString::fromUtf8(QTimeZone::systemTimeZoneId());
}

QString localEventTime(const QString &value, const QString &zone, bool end) {
    if (value.isEmpty()) return {};
    if (value.size() == 8) {
        // iCalendar's all-day end is exclusive. It is never shifted between zones.
        auto date = QDate::fromString(value, "yyyyMMdd");
        return (end ? date.addDays(-1) : date).toString(Qt::ISODate);
    }
    const bool utc = value.endsWith('Z');
    const auto source = utc ? QTimeZone::utc() : zone.isEmpty() ? QTimeZone::systemTimeZone() : QTimeZone(zone.toUtf8());
    if (!source.isValid()) return {};
    const QDateTime time(QDate::fromString(value.left(8), "yyyyMMdd"), QTime::fromString(value.mid(9, 6), "HHmmss"), source);
    return time.toString(Qt::ISODate);
}

namespace {
// WebEngine accepts ShortcutOverride for Find. Route the key before the focused item handles it.
class MailFind final : public QObject {
    bool eventFilter(QObject *window, QEvent *event) override {
        if (event->type() != QEvent::KeyPress)
            return false;
        const auto *key = static_cast<QKeyEvent *>(event);
        if (!KStandardShortcut::find().contains(QKeySequence(key->keyCombination())))
            return false;
        return QMetaObject::invokeMethod(window, "activateSearch");
    }
};

// A mail body must not be able to load trackers, local files or another document.
class MailOnly final : public QWebEngineUrlRequestInterceptor {
    void interceptRequest(QWebEngineUrlRequestInfo &info) override {
        info.block(info.resourceType() != QWebEngineUrlRequestInfo::ResourceTypeMainFrame
                   || info.requestUrl().scheme() != "mail" || info.requestMethod() != "GET");
    }
};

// The author's prefers-color-scheme rules have to follow Layang's theme, not what
// Chromium guesses for the off-the-record profile. Swapping the condition for an
// always-true or always-false viewport query keeps the rule valid at serve time.
QString applyThemeToMediaQueries(const QString &html, bool dark) {
    // The sanitizer emits normalized style blocks before the message article.
    const auto article = html.indexOf(QStringLiteral("<article id=\"m-body\""));
    if (article <= 0) return html;
    QString styles = html.left(article);
    const QString yes = QStringLiteral("@media (min-width:0px)");
    const QString no = QStringLiteral("@media (max-width:0px)");
    styles.replace(QStringLiteral("@media (prefers-color-scheme: dark)"), dark ? yes : no);
    styles.replace(QStringLiteral("@media (prefers-color-scheme: light)"), dark ? no : yes);
    return styles + html.mid(article);
}

const char *themeStyle() {
    return R"(
html, body { margin: 0; padding: 0; background: transparent; overflow: hidden; }
body { font-family: "Noto Sans", sans-serif; font-size: 13.33px; line-height: 1.4;
       color: #232629; overflow-wrap: anywhere; }
article.m { contain: layout paint; overflow-wrap: anywhere; }
p { margin: 0 0 10px; }
pre { white-space: pre-wrap; font: inherit; margin: 0; }
a { color: #2980b9; }
img { max-width: 100%; height: auto; }
span[data-blocked-image] { display:flex; align-items:center; justify-content:center; gap:6px; min-height:150px;
  color:inherit; background:rgba(128,128,128,.12); border-radius:5px; margin-bottom:12px; }
span[data-blocked-image]::before { content:''; width:16px; height:13px; border:1px solid; border-radius:2px;
  background:radial-gradient(circle at 72% 26%,currentColor 1px,transparent 2px),linear-gradient(140deg,transparent 45%,currentColor 46% 52%,transparent 53%) bottom left/70% 75% no-repeat; }
@media (max-width:480px) { span[data-blocked-image] { min-height:110px; } }
html.restricted img, html.restricted span[data-blocked-image] { display:none !important; }
html.restricted a[href] { color:inherit !important; opacity:.72; text-decoration:line-through !important; pointer-events:none; }
html.restricted a[href]::after { content:'(link turned off)'; margin-inline-start:.35em; display:inline-block; font-size:12px; }

/* Breeze Light: every colour mode is shown as sent. */
article.m.own_bg, article.m.fg_only {
  color: #222; background: #fff; border: 1px solid rgba(35, 38, 41, .16);
  border-radius: 6px; overflow: hidden;
}
article.m.none { background: transparent; }
article.m.none pre { line-height: 1.5; }
article.m.none .q { opacity: .75; }
article.m.adaptive { background: transparent; }

/* Breeze Dark: subdued, never inverted or recoloured. */
html.dark body { color: #fcfcfc; }
html.dark a { color: #1d99f3; }
html.dark article.m.none {
  background: #232629; color: rgba(252, 252, 252, .88);
  border: 1px solid rgba(252, 252, 252, .13); border-radius: 6px; padding: 12px 14px;
}
html.dark article.m.own_bg, html.dark article.m.fg_only {
  color: #222; background: #fff; border: 1px solid rgba(255, 255, 255, .08);
  border-radius: 6px; overflow: hidden; filter: brightness(.78) contrast(.96);
}
html.dark article.m.adaptive { background: transparent; filter: none; border: 0; }
)";
}

class BodyHandler final : public QWebEngineUrlSchemeHandler {
public:
    explicit BodyHandler(Mailbox &mailbox) : mailbox(mailbox) {}

    void requestStarted(QWebEngineUrlRequestJob *job) override {
        const QUrl url = job->requestUrl();
        QUrl documentUrl = url;
        documentUrl.setQuery(QString());
        const QString body = mailbox.document(documentUrl.toString());
        if (body.isNull()) {
            job->fail(QWebEngineUrlRequestJob::UrlNotFound);
            return;
        }
        const QUrlQuery query(url);
        const bool dark = query.queryItemValue(QStringLiteral("theme")) == QStringLiteral("dark");
        const bool restricted = query.hasQueryItem(QStringLiteral("restricted"));
        QString fragment = applyThemeToMediaQueries(body, dark);
        // Chromium draws a broken resource icon even for a source-less img. Only
        // copy the engine's bounded filename, never the sender's HTML attributes.
        static const QRegularExpression blocked(QStringLiteral(
            R"rx(<img(?: [\w:-]+="[^"]*")* data-blocked-image="" alt="(Image blocked(?:: [\w.-]{1,64})?)"(?: [\w:-]+="[^"]*")*>)rx"));
        fragment.replace(blocked, QStringLiteral("<span data-blocked-image=\"\" role=\"img\" aria-label=\"\\1\">\\1</span>"));
        const QString page = QStringLiteral(
            R"(<!doctype html><html lang="und" class=")")
            + (dark ? QStringLiteral("dark") : QString())
            + (restricted ? QStringLiteral(" restricted") : QString())
            + QStringLiteral(R"("><head><meta charset="utf-8">)"
                             R"(<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">)"
                             R"(<style>)")
            + QString::fromUtf8(themeStyle())
            + QStringLiteral(R"(</style></head><body>)")
            + fragment
            + QStringLiteral(R"(</body></html>)");
        auto *buffer = new QBuffer(job);
        buffer->setData(page.toUtf8());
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
    KAboutData about("layang", "Layang", "0.1.0");
    about.setLicense(KAboutLicense::GPL_V2, KAboutLicense::OnlyThisVersion);
    about.addLicense(KAboutLicense::GPL_V3, KAboutLicense::OnlyThisVersion);
    KAboutData::setApplicationData(about);
    QStringList licenses;
    for (const auto &license : about.licenses())
        licenses.append(license.name(KAboutLicense::FullName));
    app.setDesktopFileName("io.github.maman.Layang");
    app.setApplicationDisplayName("Layang");
    if (!QIcon::hasThemeIcon("mail-folder-inbox")) QIcon::setThemeName("breeze");
    app.setWindowIcon(QIcon::fromTheme("io.github.maman.Layang", QIcon(":/qml/Layang16.svg")));

    Mailbox mailbox;
    GmailSettings gmailSettings;
    MailOnly filter;
    BodyHandler handler(mailbox);
    QQuickWebEngineProfile profile;
    profile.setOffTheRecord(true);
    profile.setHttpCacheType(QQuickWebEngineProfile::NoCache);
    profile.setUrlRequestInterceptor(&filter);
    profile.installUrlSchemeHandler("mail", &handler);
    QQmlApplicationEngine engine;
    engine.addImageProvider("people", new ContactPhotos::Provider);
    engine.rootContext()->setContextProperty("findShortcut", KStandardShortcut::find().value(0).toString(QKeySequence::NativeText));
    engine.rootContext()->setContextProperty("layangLicenses", licenses);
    engine.rootContext()->setContextProperty("mailbox", &mailbox);
    engine.rootContext()->setContextProperty("gmailSettings", &gmailSettings);
    engine.rootContext()->setContextProperty("mailProfile", &profile);
    engine.load(QUrl("qrc:/qml/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    MailFind find;
    engine.rootObjects().first()->installEventFilter(&find);
    return app.exec();
}
