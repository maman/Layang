// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

#pragma once
#include <QQmlEngine>
#include <QQuickWebEngineProfile>

class Shell final : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(QString findShortcut MEMBER findShortcut CONSTANT)
    Q_PROPERTY(QStringList licenses MEMBER licenses CONSTANT)
    Q_PROPERTY(QQuickWebEngineProfile *mailProfile READ mailProfile CONSTANT)
public:
    static Shell *create(QQmlEngine *engine, QJSEngine *);
    QQuickWebEngineProfile *mailProfile() { return &profile; }
private:
    explicit Shell(QQmlEngine *engine);
    QString findShortcut;
    QStringList licenses;
    QQuickWebEngineProfile profile;
};

int runLayang();
QString localZone();
QString localEventTime(const QString &value, const QString &zone, bool end);
