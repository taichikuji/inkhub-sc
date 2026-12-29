// Bounded first-display proof using the tablet's own Qt epaper plugin.
// No raw DRM writes, waveform replacement, or persistent configuration.
#include <QGuiApplication>
#include <QQuickView>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QScreen>
#include <QTimer>
#include <QFile>
#include <QEventLoop>
#include <cstdio>

int main(int argc, char **argv) {
    QFile model("/proc/device-tree/model");
    if (!model.open(QIODevice::ReadOnly) ||
        model.readAll() != QByteArray("reMarkable Tatsu\0", 17)) {
        std::fprintf(stderr, "paper-pure-proof: expected reMarkable Tatsu\n");
        return 2;
    }
    qputenv("QT_QPA_PLATFORM", "epaper");
    qputenv("QT_QUICK_BACKEND", "epaper");
    QGuiApplication app(argc, argv);
    QQuickView view;
    view.setResizeMode(QQuickView::SizeRootObjectToView);
    const QSize size = app.primaryScreen()->size();
    std::fprintf(stderr, "paper-pure-proof: Qt %s, screen %dx%d\n",
                 qVersion(), size.width(), size.height());
    if (size != QSize(1404, 1872)) {
        std::fprintf(stderr, "paper-pure-proof: unexpected geometry\n");
        return 2;
    }
    QQmlComponent component(view.engine());
    component.setData(R"qml(
import QtQuick
Rectangle {
    width: 1404; height: 1872; color: "white"
    Text {
        anchors.horizontalCenter: parent.horizontalCenter; y: 250
        text: "InkHub"; color: "black"; font.pixelSize: 110
    }
    Text {
        anchors.horizontalCenter: parent.horizontalCenter; y: 430
        text: "Paper Pure display proof"; color: "black"; font.pixelSize: 46
    }
    Row {
        x: 102; y: 650
        Repeater {
            model: 16
            Rectangle {
                required property int index
                width: 75; height: 400
                color: Qt.rgba(index / 15, index / 15, index / 15, 1)
            }
        }
    }
    Text {
        anchors.horizontalCenter: parent.horizontalCenter; y: 1200
        text: "Stock returns automatically"; color: "black"; font.pixelSize: 42
    }
    Rectangle { x: 30; y: 30; width: 60; height: 60; color: "black" }
    Rectangle { x: 1314; y: 1782; width: 60; height: 60; color: "black" }
}
)qml", QUrl("inkhub:paper-pure-proof"));
    if (component.isLoading()) {
        QEventLoop imports;
        QObject::connect(&component, &QQmlComponent::statusChanged, &imports,
                         [&imports](QQmlComponent::Status status) {
                             if (status != QQmlComponent::Loading) imports.quit();
                         });
        QTimer::singleShot(5000, &imports, &QEventLoop::quit);
        imports.exec();
    }
    if (!component.isReady()) {
        std::fprintf(stderr, "paper-pure-proof: QML did not become ready, status %d\n",
                     int(component.status()));
        qWarning() << component.errors();
        return 3;
    }
    QObject *root = component.create();
    if (!root) {
        qWarning() << component.errors();
        return 3;
    }
    view.setContent(QUrl("inkhub:paper-pure-proof"), &component, root);
    view.resize(size);
    view.showFullScreen();
    QTimer::singleShot(15000, &app, &QCoreApplication::quit);
    return app.exec();
}
