#define main splash_main
#include "../../mainline/src/libra2-splash/libra2-splash.c"
#undef main
#include <assert.h>

int main(int argc, char **argv) {
    assert(argc == 2);
    struct grey font;
    assert(grey_load(argv[1], &font) == 0);
    assert(progress_frame(&font, 35, 123, "Checking the written system") == 0);
    assert(font.w == 1264 && font.h == 1680);
    assert(font.px[770 * font.w + 200] == 0);
    assert(font.px[770 * font.w + 900] == 255);
    assert(font.px[750 * font.w + 900] == 0);
    free(font.px);
    assert(grey_load(argv[1], &font) == 0);
    assert(progress_frame(&font, 100, 180, "Restarting InkHub...") == 0);
    assert(font.px[770 * font.w + 900] == 0);
    free(font.px);
    assert(grey_load(argv[1], &font) == 0);
    assert(progress_frame(&font, 101, 0, "Invalid") == -1);
    free(font.px);
    puts("progress: frame geometry, fill milestones and invalid percent passed");
    return 0;
}
