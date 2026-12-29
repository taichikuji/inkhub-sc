/* Public navigation regressions. Usage: TEST FONTDIR FIXTURE.epub */
#include "crengine_shim.h"
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <set>

static void need(bool value, const char* why) {
    if (!value) { std::fprintf(stderr, "anchor position: %s\n", why); std::exit(1); }
}
struct Entry { int page; std::string pos; };
int main(int argc, char** argv) {
    need(argc == 3, "provide fonts and fixture");
    cre_view* view = nullptr;
    need(cre_create(&view) == CRE_OK, "create");
    need(cre_set_font_dir(view, argv[1]) == CRE_OK, "fonts");
    need(cre_set_document_cache(view, 0) == CRE_OK, "disable cache");
    need(cre_set_page_size(view, 500, 800) == CRE_OK, "size");
    need(cre_set_font_size(view, 24) == CRE_OK, "font size");
    need(cre_open_file(view, argv[2]) == CRE_OK, "open");
    int position_version = 0;
    need(cre_position_version(view, &position_version) == CRE_OK && position_version == 20200824,
         "pinned engine exports current normalized DOM version");
    need(cre_position_version(view, nullptr) == CRE_ERR_ARG, "version needs output");
    for (int width : {500, 800, 500}) {
        need(cre_set_page_size(view, width, 800) == CRE_OK, "resize");
        int after_resize = 0;
        need(cre_position_version(view, &after_resize) == CRE_OK && after_resize == position_version,
             "layout changes do not change the position format");
        int count = 0;
        need(cre_toc_count(view, &count) == CRE_OK && count == 8, "contents count");
        std::vector<Entry> entries;
        for (int i = 0; i < count; ++i) {
            char pos[2048]; int page = -1;
            need(cre_toc_entry(view, i, nullptr, nullptr, 0, nullptr, &page,
                               pos, sizeof(pos), nullptr) == CRE_OK, "contents entry");
            entries.push_back({page, pos});
        }
        need(entries[0].page == 1, "start retains first page");
        need(entries[1].page > 1 && entries[1].page == entries[2].page,
             "leading hidden marker maps to its visible paragraph");
        need(entries[3].page > entries[1].page && entries[3].page == entries[4].page,
             "trailing hidden marker maps to its visible paragraph");
        need(entries[5].page == 0 && entries[6].page == 0,
             "hidden sections must not map to the cover or a later chapter");
        need(entries[7].page > entries[3].page, "last chapter remains after markers");
        for (int i : {1, 3, 7}) {
            int resolved = 0, current = 0;
            need(cre_position_page(view, entries[i].pos.c_str(), &resolved) == CRE_OK && resolved == entries[i].page,
                 "returned position agrees with contents page");
            need(cre_go_to_position(view, entries[i].pos.c_str()) == CRE_OK, "navigate to marker");
            need(cre_current_page(view, &current) == CRE_OK && current == resolved, "navigation lands on expected page");
        }
        // Saved targets can still contain the publisher's original empty
        // span, rather than the resolved text position returned by the TOC.
        for (int i : {1, 3}) {
            const auto slash = entries[i].pos.rfind('/');
            need(slash != std::string::npos, "marker parent path");
            const std::string original = entries[i].pos.substr(0, slash) + "/span.0";
            int resolved = 0, current = 0;
            need(cre_position_page(view, original.c_str(), &resolved) == CRE_OK && resolved == entries[i].page,
                 "original marker position resolves after restore");
            need(cre_go_to_position(view, original.c_str()) == CRE_OK, "navigate original marker");
            need(cre_current_page(view, &current) == CRE_OK && current == resolved, "original marker lands correctly");
        }
        need(cre_go_to_position(view, entries[0].pos.c_str()) == CRE_OK, "open link source");
        std::set<std::string> links;
        for (int y = 0; y < 400; y += 8) for (int x = 0; x < width; x += 8) {
            char record[4096];
            if (cre_link_at(view, x, y, record, sizeof(record), nullptr) == CRE_OK)
                links.insert(record);
        }
        need(links.size() == 4, "find four published link targets");
        for (const auto& href : links) {
            const int target = href.find("leading") != std::string::npos ? 1 :
                               href.find("trailing") != std::string::npos ? 3 : -1;
            need(cre_go_to_position(view, entries[7].pos.c_str()) == CRE_OK, "start link away from cover");
            int before_link = 0, after_link = 0;
            need(cre_current_page(view, &before_link) == CRE_OK, "before link");
            const int rc = cre_go_to_link(view, href.c_str());
            need(cre_current_page(view, &after_link) == CRE_OK, "after link");
            if (target >= 0) {
                need(rc == CRE_OK && after_link == entries[target].page, "link reaches visible marker paragraph");
            } else {
                need(rc == CRE_ERR_NOTFOUND && after_link == before_link, "hidden link leaves location unchanged");
            }
        }
        int before = 0, after = 0, unused = 0;
        need(cre_current_page(view, &before) == CRE_OK, "current page");
        for (int i : {5, 6}) {
            need(cre_position_page(view, entries[i].pos.c_str(), &unused) == CRE_ERR_NOTFOUND, "hidden page unavailable");
            need(cre_go_to_position(view, entries[i].pos.c_str()) == CRE_ERR_NOTFOUND, "hidden navigation refused");
            need(cre_current_page(view, &after) == CRE_OK && after == before, "failed navigation leaves position unchanged");
        }
    }
    int count=0, old_page=0, refreshed=0, fresh_count_page=0;
    need(cre_toc_count(view,&count)==CRE_OK,"snapshot count");
    need(cre_toc_entry(view,7,nullptr,nullptr,0,nullptr,&old_page,nullptr,0,nullptr)==CRE_OK,"snapshot last entry");
    need(cre_set_font_size(view,64)==CRE_OK,"change font after snapshot");
    need(cre_toc_entry(view,7,nullptr,nullptr,0,nullptr,&refreshed,nullptr,0,nullptr)==CRE_OK,"entry without recount after font change");
    need(cre_toc_count(view,&count)==CRE_OK,"fresh snapshot count");
    need(cre_toc_entry(view,7,nullptr,nullptr,0,nullptr,&fresh_count_page,nullptr,0,nullptr)==CRE_OK,"fresh snapshot entry");
    need(refreshed==fresh_count_page && refreshed!=old_page,"snapshot follows changed pagination");
    cre_destroy(view);
    std::puts("Anchor positions: visible boundaries, hidden sections and relayout passed");
}
