/* Read the reMarkable left page key without consuming events or changing input.
 * Exit 0: held, 1: released, 2: unavailable (startup must prefer stock).
 */
#include <fcntl.h>
#include <linux/input.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

int main(void) {
    char model[64] = {0};
    int fd = open("/proc/device-tree/model", O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 2;
    ssize_t count = read(fd, model, sizeof(model)-1);
    close(fd);
    if (count <= 0 || strcmp(model, "reMarkable 1.0")) return 2;
    for (int i = 0; i < 32; ++i) {
        char path[64], name[128] = {0};
        snprintf(path, sizeof(path), "/dev/input/event%d", i);
        fd = open(path, O_RDONLY | O_CLOEXEC);
        if (fd < 0) continue;
        unsigned char keys[(KEY_MAX+8)/8] = {0};
        int result = ioctl(fd, EVIOCGNAME(sizeof(name)), name);
        if (result < 0 || strcmp(name, "gpio-keys")) { close(fd); continue; }
        result = ioctl(fd, EVIOCGKEY(sizeof(keys)), keys);
        close(fd);
        if (result < 0) return 2;
        return (keys[KEY_LEFT/8] & (1u << (KEY_LEFT%8))) ? 0 : 1;
    }
    return 2;
}
