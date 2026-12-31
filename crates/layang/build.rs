// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

fn main() {
    #[cfg(feature = "desktop")]
    {
        let module = cxx_qt_build::QmlModule::new("Layang").depend("QtWebEngine");
        let mut builder = cxx_qt_build::CxxQtBuilder::new_qml_module(module)
            .qt_module("Gui")
            .qt_module("Widgets")
            .qt_module("Qml")
            .qt_module("Quick")
            .qt_module("Network");
        // The Flatpak BaseApp installs WebEngine outside qmake's QT_INSTALL_LIBS.
        if std::path::Path::new("/app/include/QtWebEngineQuick").is_dir() {
            builder = builder.include_dir("/app/include");
            println!("cargo::rustc-link-search=/app/lib");
            for module in ["QtWebEngineCore", "QtWebEngineQuick"] {
                builder = builder.include_dir(format!("/app/include/{module}"));
                println!("cargo::rustc-link-lib=Qt6{}", &module[2..]);
            }
        } else {
            builder = builder.qt_module("WebEngineCore").qt_module("WebEngineQuick");
        }
        println!("cargo::rustc-link-lib=KF6CoreAddons");
        println!("cargo::rustc-link-lib=KF6ConfigGui");
        for module in ["KCoreAddons", "KConfig", "KConfigGui"] {
            builder = builder.include_dir(format!("/usr/include/KF6/{module}"));
        }
        builder
            .file("src/gmail/desktop.rs")
            .file("src/gmail/settings.rs")
            .qrc("mail.qrc")
            .include_dir("src")
            .cpp_file("src/shell.h")
            .cpp_file("src/shell.cpp")
            .build();
    }
}
