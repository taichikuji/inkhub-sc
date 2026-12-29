/* Exercise real books without writing reading state or modifying the EPUB.
 * Usage: TEST FONTDIR BOOK.epub
 */
#include "crengine_shim.h"
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

static void need(bool ok, const char* why) {
    if (!ok) { std::fprintf(stderr, "book navigation: %s\n", why); std::exit(1); }
}
struct Target { int page; std::string position; };
int main(int argc, char** argv) {
    need(argc == 3, "provide fonts and book");
    cre_view* view = nullptr;
    need(cre_create(&view) == CRE_OK, "create");
    need(cre_set_font_dir(view, argv[1]) == CRE_OK, "fonts");
    need(cre_set_document_cache(view, 0) == CRE_OK, "disable cache writes");
    need(cre_set_dpi(view, 226) == CRE_OK, "DPI");
    need(cre_set_font_size(view, 48) == CRE_OK, "font size");
    need(cre_set_page_size(view, 1404, 1872) == CRE_OK, "initial geometry");
    need(cre_open_file(view, argv[2]) == CRE_OK, "open");
    for (int width : {1404, 1872, 1404}) {
        const int height = width == 1404 ? 1872 : 1404;
        need(cre_set_page_size(view, width, height) == CRE_OK, "geometry");
        int pages = 0, count = 0;
        need(cre_page_count(view, &pages) == CRE_OK && pages > 0, "page count");
        need(cre_toc_count(view, &count) == CRE_OK, "contents count");
        std::vector<Target> targets;
        for (int i = 0; i < count; ++i) {
            char pos[8192]; int page = 0;
            need(cre_toc_entry(view, i, nullptr, nullptr, 0, nullptr, &page,
                               pos, sizeof(pos), nullptr) == CRE_OK, "contents entry");
            need(page >= 0 && page <= pages, "contents page bounds");
            if (page > 0) targets.push_back({page, pos});
        }
        const size_t step = targets.size() / 20 + 1;
        for (size_t i = 0; i < targets.size(); i += step) {
            int resolved = 0, current = 0;
            need(cre_position_page(view, targets[i].position.c_str(), &resolved) == CRE_OK
                 && resolved == targets[i].page, "contents position agrees");
            need(cre_go_to_position(view, targets[i].position.c_str()) == CRE_OK, "contents navigation");
            need(cre_current_page(view, &current) == CRE_OK && current == resolved, "contents landing");
        }
        std::vector<unsigned char> pixels(width * height);
        for (int page = 1; page <= 10 && page <= pages; ++page) {
            int current = 0;
            need(cre_go_to_page(view, page) == CRE_OK, "page turn");
            need(cre_render_page(view, pixels.data(), pixels.size(), width, height, width) == CRE_OK, "render");
            need(cre_current_page(view, &current) == CRE_OK && current == page, "page turn landing");
        }
        char found[8192];
        need(cre_find(view, "the", nullptr, 1, found, sizeof(found), nullptr) == CRE_OK, "search");
        need(cre_go_to_position(view, found) == CRE_OK, "search navigation");
        char saved[8192];
        need(cre_get_position(view, saved, sizeof(saved), nullptr) == CRE_OK, "save location");
        int before = 0, after = 0;
        need(cre_current_page(view, &before) == CRE_OK, "saved page");
        need(cre_go_to_page(view, pages) == CRE_OK, "last page");
        need(cre_go_to_position(view, saved) == CRE_OK, "restore location");
        need(cre_current_page(view, &after) == CRE_OK && before == after, "restored page");
        std::printf("PASS %dx%d: %d pages, %d contents entries, search, location restore and ten rendered turns\n", width, height, pages, count);
        std::fflush(stdout);
    }
    cre_destroy(view);
}
