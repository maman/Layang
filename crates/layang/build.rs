fn main() {
    #[cfg(feature = "desktop")]
    cxx_qt_build::CxxQtBuilder::new()
        .qt_module("Gui")
        .qt_module("Widgets")
        .qt_module("Qml")
        .qt_module("Quick")
        .qt_module("WebEngineCore")
        .qt_module("WebEngineQuick")
        .file("src/gmail/desktop.rs")
        .qrc("mail.qrc")
        .include_dir("src")
        .cpp_file("src/shell.cpp")
        .build();
}
