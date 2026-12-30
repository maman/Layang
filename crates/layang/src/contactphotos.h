// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

#pragma once

#include <QBuffer>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QEventLoop>
#include <QImageReader>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QPainter>
#include <QPainterPath>
#include <QQuickImageProvider>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QThreadPool>
#include <QTimer>
#include <atomic>

namespace ContactPhotos {
constexpr int maxBytes = 512 * 1024;
constexpr int cacheBytes = 16 * 1024 * 1024;

inline QUrl photoUrl(const QString &id) {
    // Only opaque People photo paths. No credentials, query tokens, ports or arbitrary hosts.
    static const QRegularExpression allowed(
        R"(\Ahttps://lh[3-6]\.googleusercontent\.com/[a-zA-Z0-9_=/.-]+\z)");
    if (id.size() > 4096) return {};
    const QString url = QUrl::fromPercentEncoding(id.toUtf8());
    return allowed.match(url).hasMatch() ? QUrl(url, QUrl::StrictMode) : QUrl();
}

inline QByteArray fetch(const QUrl &url) {
    // Isolated from WebEngine and the authenticated mail client. Reject all redirects.
    QNetworkAccessManager manager;
    QNetworkRequest request(url);
    request.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::AuthenticationReuseAttribute, QNetworkRequest::Manual);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    request.setRawHeader("Accept-Encoding", "identity");
    QNetworkReply *reply = manager.get(request);
    reply->setReadBufferSize(maxBytes + 1);
    QEventLoop loop;
    QObject::connect(reply, &QNetworkReply::readyRead, &loop, [reply] {
        if (reply->bytesAvailable() > maxBytes) reply->abort();
    });
    QObject::connect(reply, &QNetworkReply::finished, &loop, &QEventLoop::quit);
    QTimer::singleShot(5000, reply, &QNetworkReply::abort);
    if (!reply->isFinished()) loop.exec();
    if (reply->error() != QNetworkReply::NoError || reply->bytesAvailable() > maxBytes
        || reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() != 200)
        return {};
    return reply->read(maxBytes);
}

inline QImage decode(QByteArray &bytes) {
    if (bytes.isEmpty() || bytes.size() > maxBytes) return {};
    QBuffer stream(&bytes);
    stream.open(QIODevice::ReadOnly);
    QImageReader reader(&stream);
    const auto format = reader.format();
    if (format != "jpeg" && format != "png" && format != "webp") return {};
    const QSize size = reader.size();
    if (size.isEmpty() || size.width() > 1024 || size.height() > 1024) return {};
    if (size.width() > 128 || size.height() > 128)
        reader.setScaledSize(size.scaled(128, 128, Qt::KeepAspectRatio));
    const QImage source = reader.read();
    if (source.isNull()) return {};

    // Mask once here rather than allocating a shader layer per delegate.
    QImage result(128, 128, QImage::Format_ARGB32_Premultiplied);
    result.fill(Qt::transparent);
    QPainter painter(&result);
    painter.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
    QPainterPath circle;
    circle.addEllipse(QRectF(result.rect()));
    painter.setClipPath(circle);
    const int edge = qMin(source.width(), source.height());
    painter.drawImage(result.rect(), source, QRect((source.width() - edge) / 2,
                                                  (source.height() - edge) / 2, edge, edge));
    return result;
}

inline void store(const QDir &dir, const QString &path, const QByteArray &bytes) {
    if (bytes.isEmpty() || bytes.size() > maxBytes || !dir.mkpath(".")) return;
    // Hits touch mtime. Keep newest first and bound metadata for tiny thumbnails too.
    qint64 used = bytes.size();
    int count = 1;
    const auto files = dir.entryInfoList({"*.photo"}, QDir::Files | QDir::NoSymLinks, QDir::Time);
    for (const auto &file : files) {
        used += file.size();
        ++count;
        if ((used > cacheBytes || count > 1024 || file.size() > maxBytes)
            && !QFile::remove(file.filePath())) return;
    }
    QSaveFile file(path);
    if (file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size()) file.commit();
}

inline QImage load(const QUrl &url) {
    if (!url.isValid()) return {};
    const QDir dir(QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + "/contact-photos");
    const auto key = QCryptographicHash::hash(url.toEncoded(), QCryptographicHash::Sha256).toHex();
    const QString path = dir.filePath(QString::fromLatin1(key) + ".photo");
    QFile file(path);
    if (!QFileInfo(file).isSymLink() && file.open(QIODevice::ReadOnly)) {
        auto bytes = file.read(maxBytes + 1);
        const QImage cached = decode(bytes);
        if (!cached.isNull()) {
            file.setFileTime(QDateTime::currentDateTimeUtc(), QFileDevice::FileModificationTime);
            return cached;
        }
        file.remove();
    }
    auto bytes = fetch(url);
    const QImage image = decode(bytes);
    if (!image.isNull()) store(dir, path, bytes);
    return image;
}

class Response final : public QQuickImageResponse {
public:
    void cancel() override { cancelled = true; }
    void run(const QString &id) {
        if (!cancelled) image = load(photoUrl(id));
        emit finished();
    }
    QString errorString() const override {
        return image.isNull() ? QStringLiteral("Contact photo unavailable") : QString();
    }
    QQuickTextureFactory *textureFactory() const override {
        return image.isNull() ? nullptr : QQuickTextureFactory::textureFactoryForImage(image);
    }
private:
    std::atomic_bool cancelled{false};
    QImage image;
};

class Provider final : public QQuickAsyncImageProvider {
public:
    // Serialize cache updates and decodes without occupying Qt Quick's shared image loader.
    Provider() { pool.setMaxThreadCount(1); }
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &) override {
        auto *response = new Response;
        pool.start([response, id] { response->run(id); });
        return response;
    }
private:
    QThreadPool pool;
};
}
