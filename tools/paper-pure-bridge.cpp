// Shared private-tree bridge to the tablet's installed Qt epaper engine.
// Control uses a socket on fd 0; vendor stdout remains a diagnostic stream.
// ABI calls are enabled only for the exact inspected scenegraph library.
#include <QGuiApplication>
#include <QQuickView>
#include <QQuickItem>
#include <QQuickImageProvider>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QSocketNotifier>
#include <QEventLoop>
#include <QTimer>
#include <QElapsedTimer>
#include <QFile>
#include <QCryptographicHash>
#include <QScreen>
#include <QLibrary>
#include <QMetaEnum>
#include <QMetaMethod>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/prctl.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <signal.h>
#include <fcntl.h>
#include <unistd.h>
#include <cerrno>
#include <cstdio>
#include <cstring>

// THE PAPER PURE SLEEPS BY ITSELF: stock arms kernel autosleep, and InkHub
// keeps it on and holds a wake lock only while it works (ruled 23 September
// 2026; inkhub-platform-linux/src/wakelock.rs has the rest). This bridge
// holds one from taking a frame until its queue has drained, which is where
// the display PMIC's own wakeup source takes over, so autosleep cannot
// freeze a drive halfway. Thirty seconds is a ceiling, never the plan: a
// drive that never drains cannot keep the tablet awake for ever. Off unless
// INKHUB_KERNEL_WAKE_LOCK names the directory holding wake_lock.
static void bridgeWakeLock(bool hold)
{
    static const QByteArray dir = qgetenv("INKHUB_KERNEL_WAKE_LOCK");
    if (dir.isEmpty()) return;
    const QByteArray path = dir + (hold ? "/wake_lock" : "/wake_unlock");
    const int fd = open(path.constData(), O_WRONLY | O_CLOEXEC);
    if (fd < 0) return;
    const char *line = hold ? "inkhub-paper-pure-bridge 30000000000" : "inkhub-paper-pure-bridge";
    ssize_t n;
    do n = write(fd, line, std::strlen(line));
    while (n < 0 && errno == EINTR);
    close(fd);
}

static constexpr int W = 1404, H = 1872, BYTES = W * H * 2;
static constexpr char PLUGIN[] = "/usr/lib/plugins/scenegraph/libqsgepaper.so";
static QByteArray verifiedHash(const QByteArray &model) {
    if (model == QByteArray("reMarkable Tatsu\0", 17))
        return "00994ef287cc69fdedfdf9ae8fb05bb99e8e3c1b2d06d9b3eff804afe80f5588";
    if (model == QByteArray("reMarkable 2.0\0", 15))
        return "4f8a352a45550679bef3e5a800393e7289cbb43377e33b42ceed23f89ca6b831";
    return {};
}

class Surface final : public QQuickImageProvider {
    const uchar *pixels;
public:
    unsigned copies = 0;
    explicit Surface(const uchar *p) : QQuickImageProvider(Image), pixels(p) {}
    QImage requestImage(const QString &, QSize *size, const QSize &) override {
        if (size) *size = QSize(W, H);
        auto image = QImage(pixels, W, H, W * 2, QImage::Format_RGB16).copy();
        if (!image.isNull()) ++copies;
        return image;
    }
};

static bool reply(const QByteArray &line) {
    ssize_t n;
    do { n = send(0, line.constData(), size_t(line.size()), MSG_NOSIGNAL); }
    while (n < 0 && errno == EINTR);
    return n == line.size();
}

int main(int argc, char **argv) {
    if (argc != 2) { std::fprintf(stderr, "usage: paper-pure-bridge SURFACE\n"); return 2; }
    QFile model("/proc/device-tree/model"), pluginFile(PLUGIN);
    if (!model.open(QIODevice::ReadOnly) || !pluginFile.open(QIODevice::ReadOnly)) return 2;
    const QByteArray expectedHash = verifiedHash(model.readAll());
    if (expectedHash.isEmpty()) return 2;
    QCryptographicHash hash(QCryptographicHash::Sha256);
    if (!hash.addData(&pluginFile) || hash.result().toHex() != expectedHash) {
        std::fprintf(stderr, "paper-pure-bridge: unverified vendor display library\n"); return 2;
    }
    // A read-only preflight for deployment: no Qt application or panel open.
    if (std::strcmp(argv[1], "--check") == 0) return 0;
    const int fd = open(argv[1], O_RDONLY | O_CLOEXEC);
    struct stat st{};
    if (fd < 0 || fstat(fd, &st) || st.st_size != BYTES) return 2;
    const int seals = fcntl(fd, F_GET_SEALS);
    const int required = F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL;
    if (seals < 0 || (seals & required) != required) { close(fd); return 2; }
    auto *pixels = static_cast<const uchar *>(mmap(nullptr, BYTES, PROT_READ, MAP_SHARED, fd, 0));
    close(fd);
    if (pixels == MAP_FAILED) return 2;

    // Arrange graceful Qt shutdown on parent death or service stop.
    sigset_t stopSignals;
    sigemptyset(&stopSignals); sigaddset(&stopSignals, SIGTERM); sigaddset(&stopSignals, SIGINT);
    if (sigprocmask(SIG_BLOCK, &stopSignals, nullptr)) return 2;
    const pid_t parent = getppid();
    if (prctl(PR_SET_PDEATHSIG, SIGTERM) || parent == 1 || getppid() != parent) return 2;
    const int signalFd = signalfd(-1, &stopSignals, SFD_CLOEXEC | SFD_NONBLOCK);
    if (signalFd < 0) return 2;
    qputenv("QT_QPA_PLATFORM", "epaper");
    qputenv("QT_QUICK_BACKEND", "epaper");
    qputenv("QSG_RENDER_LOOP", "basic");
    int result = 1;
    {
        QGuiApplication app(argc, argv);
        if (app.primaryScreen()->size() != QSize(W, H)) return 2;
        QLibrary vendor(PLUGIN);
        using Instance = void *(*)();
        using Sync = void (*)(void *);
        auto instance = reinterpret_cast<Instance>(vendor.resolve("_ZN13EPFramebuffer8instanceEv"));
        auto sync = reinterpret_cast<Sync>(vendor.resolve("_ZN19EPFramebufferSwtcon4syncEv"));
        // Exported by both checksum-pinned engines. The inspected mode-map
        // constructor uses this enum as the default for each new frame.
        auto uiMode = reinterpret_cast<int *>(vendor.resolve("_ZN15EPScreenModeMap12uiScreenModeE"));
        if (!instance || !sync || !uiMode || *uiMode != 4) return 2;
        const int contentMode = *uiMode;
        auto *framebuffer = static_cast<QObject *>(instance());
        if (!framebuffer || framebuffer->metaObject()->indexOfMethod("scheduleGhostRemoval()") < 0)
            return 2;
        auto modeMeta = reinterpret_cast<const QMetaObject *>(vendor.resolve("_ZN16EPScreenModeItem16staticMetaObjectE"));
        if (modeMeta) {
            for (int e = modeMeta->enumeratorOffset(); e < modeMeta->enumeratorCount(); ++e) {
                const QMetaEnum values = modeMeta->enumerator(e);
                for (int k = 0; k < values.keyCount(); ++k)
                    std::fprintf(stderr, "paper-pure-bridge: mode %s.%s=%d\n",
                                 values.name(), values.key(k), values.value(k));
            }
        }
        auto frameMeta = reinterpret_cast<const QMetaObject *>(vendor.resolve("_ZN13EPFramebuffer16staticMetaObjectE"));
        if (frameMeta) {
            for (int m = frameMeta->methodOffset(); m < frameMeta->methodCount(); ++m)
                std::fprintf(stderr, "paper-pure-bridge: framebuffer method %s\n",
                             frameMeta->method(m).methodSignature().constData());
        }
        QQuickView view;
        auto *surface = new Surface(pixels);
        view.engine()->addImageProvider("surface", surface);
        QQmlComponent component(view.engine());
        component.setData(R"qml(
import QtQuick
Image {
    width: 1404; height: 1872
    property int serial: 0
    source: "image://surface/" + serial
    cache: false; asynchronous: false; smooth: false
}
)qml", QUrl("file:///inkhub-paper-pure-bridge.qml"));
        if (component.isLoading()) {
            QEventLoop imports;
            QObject::connect(&component, &QQmlComponent::statusChanged, &imports,
                [&imports](QQmlComponent::Status s) { if (s != QQmlComponent::Loading) imports.quit(); });
            QTimer::singleShot(5000, &imports, &QEventLoop::quit);
            imports.exec();
        }
        if (!component.isReady()) { qWarning() << component.errors(); return 3; }
        QObject *root = component.create();
        if (!root) { qWarning() << component.errors(); return 3; }
        view.setContent(QUrl(), &component, root);
        view.resize(W, H);
        QSocketNotifier input(0, QSocketNotifier::Read);
        QSocketNotifier stop(signalFd, QSocketNotifier::Read);
        QObject::connect(&stop, &QSocketNotifier::activated, &app, [&app] { app.quit(); });
        QByteArray buffered;
        bool updating = false;
        quint32 marker = 0;
        int serial = 0;
        bool full = false;
        QElapsedTimer driveTime;
        QObject::connect(&view, &QQuickWindow::frameSwapped, &app, [&] {
            if (!updating) return;
            // The inspected sync drains the engine update queues. It is not
            // advertised as a measured physical glass-settling timestamp.
            sync(instance());
            std::fprintf(stderr, "paper-pure-bridge: marker %u %s queue drained in %lld ms\n",
                         marker, full ? "full" : "partial", static_cast<long long>(driveTime.elapsed()));
            const bool sent = reply(QByteArray("DONE ") + QByteArray::number(marker) + '\n');
            updating = false;
            bridgeWakeLock(false);
            if (!sent) { app.exit(4); return; }
            input.setEnabled(true);
        }, Qt::QueuedConnection);
        QObject::connect(&input, &QSocketNotifier::activated, &app, [&] {
            char bytes[128];
            const ssize_t n = recv(0, bytes, sizeof(bytes), MSG_DONTWAIT);
            if (n == 0) { app.quit(); return; }
            if (n < 0) { if (errno != EAGAIN && errno != EINTR) app.exit(4); return; }
            buffered.append(bytes, int(n));
            if (buffered.size() > 128) { app.exit(4); return; }
            const auto end = buffered.indexOf('\n');
            if (end < 0) return;
            // Exactly one command in flight, enforced by the Rust owner.
            if (end != buffered.size() - 1) { app.exit(4); return; }
            const auto fields = buffered.trimmed().split(' ');
            buffered.clear();
            if (fields.size() == 1 && fields[0] == "QUIT") { app.quit(); return; }
            bool valid = false;
            const quint32 requested = fields.size() == 2 ? fields[1].toUInt(&valid) : 0;
            if (!valid || !requested) { app.exit(4); return; }
            if (fields[0] == "SYNC") {
                sync(instance());
                if (!reply("OK " + QByteArray::number(requested) + '\n')) app.exit(4);
            } else if (fields[0] == "UPDATE" || fields[0] == "FULL" || fields[0] == "FAST") {
                bridgeWakeLock(true);
                marker = requested; updating = true; input.setEnabled(false);
                full = fields[0] == "FULL";
                // FAST remains accepted for READY 4 clients, but it is an input
                // hint, not permission to use the vendor's animation waveform.
                // That mode reduced queue time but left visible ghosts in use.
                // Keep changed-pixel batching and the normal content waveform.
                *uiMode = contentMode;
                driveTime.start();
                // In the checksum-pinned driver this sets the next-swap
                // ghost-removal flag. swapBuffers expands it to QImage::rect,
                // not just Qt's changed-pixel region: blank margins clean too.
                // Schedule before the new frame, avoiding a second redraw.
                if (full && !QMetaObject::invokeMethod(framebuffer, "scheduleGhostRemoval", Qt::DirectConnection)) {
                    app.exit(6); return;
                }
                serial = serial == 2147483647 ? 0 : serial + 1;
                const auto before = surface->copies;
                root->setProperty("serial", serial);
                // The immutable Qt image must exist before the SDK client
                // is allowed to overwrite its shared pixels. Refuse rather
                // than acknowledge a deferred/asynchronous image load.
                if (surface->copies != before + 1) { app.exit(5); return; }
                if (!reply("OK " + QByteArray::number(marker) + '\n')) { app.exit(4); return; }
                // Opening the helper must not redraw yesterday's surface:
                // on wake it still contains the sleep cover. Show only
                // after the owner has supplied its restored page.
                if (!view.isVisible()) view.showFullScreen();
                view.update();
            } else { app.exit(4); }
        });
        if (!reply("READY 4\n")) return 4;
        result = app.exec();
        // Qt's vendor destructors drain the final drive and park the panel.
    }
    close(signalFd);
    munmap(const_cast<uchar *>(pixels), BYTES);
    return result;
}
