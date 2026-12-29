// The backlink must resolve through the production fallback-directory walk,
// with no question-mark replacement. Run in its own process: fonts are global.
// SPDX-License-Identifier: GPL-2.0-or-later
#include "crengine_shim.h"
#include "lvfntman.h"
#include "lvfont.h"
#include "lvdocview.h"
#include "lvgraydrawbuf.h"
#include "ldomdocument.h"
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <initializer_list>
#include <string>
#include <vector>
#include <unistd.h>

static void require(bool ok, const char* message) {
    if (!ok) {
        std::fprintf(stderr, "font fallback FAILED: %s\n", message);
        std::exit(1);
    }
}

// Build a small TTC from the shipped regular/bold SFNT files. Repeating the
// regular offset makes the middle face a duplicate, before a valid bold face.
// Table offsets in a TTC are relative to the collection, not the member SFNT.
static unsigned read_be32(const std::vector<unsigned char>& bytes, size_t at) {
    require(at + 4 <= bytes.size(), "read collection fixture table offset");
    return (unsigned(bytes[at]) << 24) | (unsigned(bytes[at + 1]) << 16) |
           (unsigned(bytes[at + 2]) << 8) | unsigned(bytes[at + 3]);
}

static void write_be32(std::vector<unsigned char>& bytes, size_t at, unsigned value) {
    require(at + 4 <= bytes.size(), "write collection fixture table offset");
    for (int byte = 3; byte >= 0; --byte) {
        bytes[at + byte] = value & 255;
        value >>= 8;
    }
}

static unsigned append_sfnt(std::vector<unsigned char>& collection, const std::string& path) {
    FILE* file = std::fopen(path.c_str(), "rb");
    require(file != nullptr, "open shipped collection fixture member");
    require(std::fseek(file, 0, SEEK_END) == 0, "size collection fixture member");
    long length = std::ftell(file);
    require(length >= 12, "valid collection fixture member size");
    std::rewind(file);
    std::vector<unsigned char> member(static_cast<size_t>(length));
    require(std::fread(member.data(), 1, member.size(), file) == member.size(), "read collection fixture member");
    require(std::fclose(file) == 0, "close collection fixture member");
    require(read_be32(member, 0) == 0x00010000, "fixture member is TrueType SFNT");
    unsigned base = collection.size();
    unsigned tables = (unsigned(member[4]) << 8) | member[5];
    require(12 + tables * 16 <= member.size(), "fixture member table directory fits");
    for (unsigned i = 0; i < tables; ++i) {
        size_t record = 12 + i * 16;
        unsigned offset = read_be32(member, record + 8);
        unsigned size = read_be32(member, record + 12);
        require(offset <= member.size() && size <= member.size() - offset, "fixture member table fits");
        // The head checksum adjustment is unused for a font collection.
        if (read_be32(member, record) == 0x68656164) {
            require(size >= 12, "fixture head table fits");
            write_be32(member, offset + 8, 0);
        }
        write_be32(member, record + 8, base + offset);
    }
    collection.insert(collection.end(), member.begin(), member.end());
    while (collection.size() % 4)
        collection.push_back(0);
    return base;
}

static void check_collection_registration(const char* reader_fonts, const char* georgia_fonts) {
    char directory[] = "/tmp/libra2-font-collection-XXXXXX";
    require(mkdtemp(directory) != nullptr, "create collection fixture directory");
    std::string path = std::string(directory) + "/duplicate.ttc";
    std::vector<unsigned char> collection(24, 0);
    write_be32(collection, 0, 0x74746366); // ttcf
    write_be32(collection, 4, 0x00010000);
    write_be32(collection, 8, 3);
    unsigned regular = append_sfnt(collection, std::string(reader_fonts) + "/Gelasio/Gelasio-Regular.ttf");
    unsigned bold = append_sfnt(collection, std::string(reader_fonts) + "/Gelasio/Gelasio-Bold.ttf");
    write_be32(collection, 12, regular);
    write_be32(collection, 16, regular);
    write_be32(collection, 20, bold);
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != nullptr, "create duplicate collection fixture");
    require(std::fwrite(collection.data(), 1, collection.size(), file) == collection.size(), "write duplicate collection fixture");
    require(std::fclose(file) == 0, "close duplicate collection fixture");
    cre_view* view = nullptr;
    require(cre_create(&view) == CRE_OK, "create isolated collection font manager");
    require(fontMan->RegisterFont(lString8(path.c_str())), "new collection preserves registration success after duplicate");
    LVArray<int> weights;
    fontMan->GetAvailableFontWeights(weights, lString8("Gelasio"));
    bool has_regular = false, has_bold = false;
    for (int i = 0; i < weights.length(); ++i) {
        has_regular |= weights[i] == 400;
        has_bold |= weights[i] == 700;
    }
    require(has_regular && has_bold, "collection registers unique bold face after duplicate regular");
    require(!fontMan->RegisterFont(lString8(path.c_str())), "already registered collection reports no new faces");
    cre_destroy(view);
    view = nullptr;
    require(cre_create(&view) == CRE_OK, "create collection-directory view");
    require(cre_set_font_dir(view, directory) == CRE_OK, "directory containing only duplicate collection succeeds");
    cre_destroy(view);
    unlink(path.c_str());
    rmdir(directory);
    if (georgia_fonts) {
        // No reader/UI roots may conceal the result of this collection alone.
        std::string georgia = std::string(georgia_fonts) + "/Georgia.ttf";
        view = nullptr;
        require(cre_create(&view) == CRE_OK, "create isolated Georgia font manager");
        require(fontMan->RegisterFont(lString8(georgia.c_str())), "original Georgia collection reports initial registration success");
        lString32Collection faces;
        fontMan->getFaceList(faces);
        require(faces.length() == 1 && faces[0] == lString32("Georgia"), "isolated collection registers Georgia only");
        require(!fontMan->RegisterFont(lString8(georgia.c_str())), "Georgia repeat reports no new faces");
        cre_destroy(view);
    }
    std::printf("duplicate collection registration: passed%s\n", georgia_fonts ? " (including original Georgia)" : "");
}

static void configure(LVDocView& doc, bool cache, const char* face) {
    doc.setDocumentCacheAllowed(cache);
    doc.setMinFileSizeToCache(30000);
    doc.setViewMode(DVM_PAGES, 1);
    doc.setPageHeaderInfo(0);
    doc.setShowCover(false);
    doc.setFontSize(44);
    doc.setDefaultFontFace(lString8(face));
    doc.setPageMargins(lvRect(0, 0, 0, 0));
    doc.setStyleSheet(lString8("html,body,p{display:block}head,title,style,.hidden{display:none}"
                             "body{font-size:44px;margin:0;padding:0}p{margin:0;padding:0}"));
    doc.Resize(600, 900);
}

static std::vector<unsigned char> render(LVDocView& doc) {
    doc.Render();
    doc.goToPage(0);
    LVGrayDrawBuf draw(600, 900, 8);
    doc.Draw(draw, false);
    std::vector<unsigned char> pixels;
    for (int y = 0; y < 900; ++y)
        pixels.insert(pixels.end(), draw.GetScanLine(y), draw.GetScanLine(y) + 600);
    return pixels;
}

static void check_cached_chain(cre_view* fonts, const char* face, const lString8& complete_chain) {
    // The previous production chain had the same registered body fonts, but
    // omitted the ordinary text fallback. Cache that real broken state.
    std::string old_chain = complete_chain.c_str();
    require(old_chain.find("Gelasio;") == 0, "production chain begins with shipped Gelasio");
    old_chain.erase(0, std::strlen("Gelasio;"));
    // Reproduce the pre-text-fallback chain even when the new broad serif is
    // registered: otherwise it would conceal the old missing-fraction pixels.
    const std::string broad_serif = " Noto Serif;";
    size_t broad = old_chain.find(broad_serif);
    if (broad != std::string::npos)
        old_chain.erase(broad, broad_serif.size());
    char directory[] = "/tmp/libra2-font-cache-XXXXXX";
    require(mkdtemp(directory) != NULL, "create font cache fixture directory");
    std::string path = std::string(directory) + "/fractions.html";
    std::string cache = std::string(directory) + "/cache";
    std::string html = "<!DOCTYPE html><html><head><title>Fractions</title></head><body>"
                       "<p>85179⅓ 15293⅔ ⁵⁄₁₁</p><div class=\"hidden\">";
    html.append(70000, 'x');
    html += "</div></body></html>";
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != NULL, "create font cache source");
    require(std::fwrite(html.data(), 1, html.size(), file) == html.size(), "write font cache source");
    require(std::fclose(file) == 0, "close font cache source");
    require(cre_set_cache_dir(fonts, cache.c_str(), 8) == CRE_OK, "set font cache directory");
    std::vector<unsigned char> broken, reopened, fresh;
    fontMan->SetFallbackFontFaces(lString8(old_chain.c_str()));
    {
        LVDocView doc;
        configure(doc, true, face);
        require(doc.LoadDocument(path.c_str()), "load old-chain cache source");
        broken = render(doc);
        require(doc.swapToCache(), "save document formatted with old fallback chain");
    }
    fontMan->SetFallbackFontFaces(complete_chain);
    {
        LVDocView doc;
        configure(doc, true, face);
        require(doc.LoadDocument(path.c_str()), "reopen old-chain cached document");
        require(doc.getDocument()->isOpenFromCache(), "document really reopens persistent cache");
        reopened = render(doc);
    }
    {
        LVDocView doc;
        configure(doc, false, face);
        require(doc.LoadDocument(path.c_str()), "load fresh complete-chain document");
        fresh = render(doc);
    }
    require(reopened == fresh, "changed fallback chain reflows old cache to fresh pixels");
    require(reopened != broken, "text fallback changes the previous missing-fraction pixels");
    std::printf("text-fallback cache reflow: %s\n", face);
}

static void check_variation_selectors(const char* face) {
    const lString8 saved = fontMan->GetFallbackFontFaces();
    // With no fallback, filterChar is exercised even for a supported base.
    // With the production chain, scissors must reach the Symbols 2 face.
    const shaping_mode_t saved_mode = fontMan->GetShapingMode();
    for (shaping_mode_t mode : {SHAPING_MODE_FREETYPE, SHAPING_MODE_HARFBUZZ_LIGHT, SHAPING_MODE_HARFBUZZ}) {
        fontMan->SetShapingMode(mode);
        for (bool fallback : {false, true}) {
            fontMan->SetFallbackFontFaces(fallback ? saved : lString8());
            const char* base = fallback ? "Cut ✂" : "Text A";
            std::vector<unsigned char> expected;
            for (const char* selector : {"", "&#xFE0E;", "&#xFE0F;", "&#xFE00;", "&#xE0100;"}) {
                char path[] = "/tmp/libra2-selector-XXXXXX";
                int fd = mkstemp(path);
                require(fd >= 0, "create selector fixture");
                std::string html = std::string("<html><body><p>") + base + selector + " end</p></body></html>";
                require(write(fd, html.data(), html.size()) == (ssize_t)html.size(), "write selector fixture");
                close(fd);
                LVDocView doc;
                configure(doc, false, face);
                require(doc.LoadDocument(path), "load selector fixture");
                auto pixels = render(doc);
                unlink(path);
                if (!*selector) expected = pixels;
                else require(pixels == expected, "unsupported selector adds no ink or width");
            }
        }
    }
    fontMan->SetShapingMode(saved_mode);
    fontMan->SetFallbackFontFaces(saved);
    std::printf("variation-selector pixels and width: passed\n");
}

int main(int argc, char **argv) {
    if (argc != 3 && argc != 4) {
        std::fprintf(stderr, "usage: %s UI_FONTDIR READER_FONTDIR [GEORGIA_FONTDIR]\n", argv[0]);
        return 2;
    }
    check_collection_registration(argv[2], argc == 4 ? argv[3] : nullptr);
    // Exactly one registered face places the real regular font at index zero.
    // A missing family must still be rejected, rather than matching its zero score.
    char first_dir[] = "/tmp/libra2-first-font-XXXXXX";
    require(mkdtemp(first_dir) != NULL, "create first-font fixture directory");
    std::string regular = std::string(argv[2]) + "/Gelasio/Gelasio-Regular.ttf";
    std::string first_font = std::string(first_dir) + "/first.ttf";
    require(symlink(regular.c_str(), first_font.c_str()) == 0, "link only Gelasio regular");
    cre_view* first = nullptr;
    require(cre_create(&first) == CRE_OK, "create index-zero view");
    require(cre_set_font_dir(first, first_dir) == CRE_OK, "register index-zero font");
    require(fontMan->GetFallbackFontFaces() == lString8("Gelasio"), "index-zero family accepted as fallback");
    {
        LVFontRef fallback = fontMan->GetFallbackFont(44, 400, false, 0);
        LVFont::glyph_info_t glyph;
        require(!fallback.isNull() && fallback->getGlyphInfo(0x2153, &glyph, 0), "index-zero fallback supplies thirds");
    }
    fontMan->SetFallbackFontFaces(lString8("Libra2 Missing Family"));
    require(fontMan->GetFallbackFontFaces().empty(), "unregistered family rejected");
    cre_destroy(first);
    unlink(first_font.c_str());
    rmdir(first_dir);
    std::printf("index-zero and absent-family fallback: passed\n");
    cre_view *view = nullptr;
    if (cre_create(&view) != CRE_OK || cre_set_font_dir(view, argv[1]) != CRE_OK)
        return 2;
    int failures = 0;
    {
        LVFontRef body = fontMan->GetFont(44, 400, false, css_ff_serif, lString8("Noto Serif"));
        LVFont::glyph_info_t glyph;
        if (body.isNull() || body->getGlyphInfo(0x21a9, &glyph, 0)) {
            std::fprintf(stderr, "baseline body must lack U+21A9 before adding fallback\n");
            failures++;
        }
    }
    if (cre_set_font_dir(view, argv[2]) != CRE_OK)
        return 2;
    char chain[4096];
    if (cre_fallback_faces(view, chain, sizeof(chain), nullptr) != CRE_OK ||
        !std::strstr(chain, "Noto Sans Math")) {
        std::fprintf(stderr, "production fallback walk did not add Noto Sans Math\n");
        failures++;
    }
    // Probe a new body instance at several reading sizes and both weights.
    // def_char=0 forbids a replacement glyph from making the test pass.
    for (int size : {22, 44, 62}) {
        for (int weight : {400, 700}) {
            LVFontRef body = fontMan->GetFont(size, weight, false, css_ff_serif, lString8("Noto Serif"));
            for (lUInt32 code = 0x2190; code <= 0x21ff; ++code) {
                LVFont::glyph_info_t glyph;
                if (body.isNull() || !body->getGlyphInfo(code, &glyph, 0) ||
                    glyph.blackBoxX == 0 || glyph.blackBoxY == 0) {
                    std::fprintf(stderr, "missing arrow U+%04X at %d/%d\n", code, size, weight);
                    failures++;
                }
            }
        }
    }
    std::printf("arrow-fallback-failures: %d\n", failures);
    cre_destroy(view);

    // A separate font manager, with ONLY the actual shipped reader tree.
    // Loading UI fonts here would silently supply Noto Serif and conceal the
    // production gap. Cabin lacks thirds; the optional owner Georgia TTC
    // also lacks superscript five and subscript one. Both must borrow glyphs.
    view = nullptr;
    require(cre_create(&view) == CRE_OK, "create production-font view");
    require(cre_set_font_dir(view, argv[2]) == CRE_OK, "load only production reader fonts");
    if (argc == 4)
        require(cre_set_font_dir(view, argv[3]) == CRE_OK, "load actual Georgia collection");
    require(cre_fallback_faces(view, chain, sizeof(chain), nullptr) == CRE_OK, "read production chain");
    std::printf("production text chain: %s\n", chain);
    // Visible non-Latin-1 characters from the actual Wealth of Nations EPUB,
    // plus the existing Latin-1 numeric probes. Keep the ordinary and polytonic
    // Greek forms: the UI font tree must not supply missing reader glyphs.
    // U+2060 WORD JOINER is deliberately excluded: it has no visible ink.
    const lUInt32 book_glyphs[] = {
        0x00b2u, 0x00b3u, 0x00b9u, 0x00bcu, 0x00bdu, 0x00beu,
        0x0152u, 0x0153u, // OE ligatures
        0x03afu, 0x03b1u, 0x03b4u, 0x03b5u, 0x03b7u, 0x03b9u,
        0x03bau, 0x03bbu, 0x03bcu, 0x03bfu, 0x03c0u, 0x03c1u,
        0x03c2u, 0x03c3u, 0x03c4u, 0x03c5u, 0x1f00u, 0x1ff6u,
        0x2013u, 0x2014u, 0x2018u, 0x2019u, 0x201cu, 0x201du,
        0x2026u, 0x2044u,
        0x2070u, 0x2074u, 0x2075u, 0x2076u, 0x2077u, 0x2078u, 0x2079u,
        0x2080u, 0x2081u, 0x2082u, 0x2083u, 0x2084u,
        0x2085u, 0x2086u, 0x2087u, 0x2088u, 0x2089u,
        0x2151u, 0x2153u, 0x2154u, 0x2155u, 0x2158u,
        0x2159u, 0x215au, 0x215bu, 0x215eu, 0x21a9u, 0x2702u,
    };
    std::vector<const char*> body_faces(1, "Cabin");
    if (argc == 4)
        body_faces.push_back("Georgia");
    for (const char* face : body_faces) {
        for (int size : {22, 44, 65}) {
            for (int weight : {400, 700}) {
                LVFontRef body = fontMan->GetFont(size, weight, false, css_ff_serif, lString8(face));
                require(!body.isNull() && body->getTypeFace() == lString8(face), "probe uses requested body face");
                for (lUInt32 code : book_glyphs) {
                    LVFont::glyph_info_t glyph;
                    if (!body->getGlyphInfo(code, &glyph, 0) || !glyph.blackBoxX || !glyph.blackBoxY) {
                        std::fprintf(stderr, "missing text glyph U+%04X in %s at %d/%d\n", code, face, size, weight);
                        failures++;
                    }
                }
            }
        }
    }
    if (!failures)
        check_cached_chain(view, argc == 4 ? "Georgia" : "Cabin", lString8(chain));
    check_variation_selectors(argc == 4 ? "Georgia" : "Cabin");
    std::printf("text-fallback-failures: %d\n", failures);
    cre_destroy(view);
    return failures ? 1 : 0;
}
