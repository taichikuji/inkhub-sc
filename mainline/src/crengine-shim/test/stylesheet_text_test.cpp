/* Decoded stylesheet reuse, limits and invalidation. Uses disposable files. */
#include "crengine_shim.h"
#include <ldomdocument.h>
#include <lvdocview.h>
#include <lvdocprops.h>
#include <lvstreamutils.h>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <unistd.h>
static void need(bool ok, const char* message) {
    if (!ok) { std::fprintf(stderr, "stylesheet text: %s\n", message); std::exit(1); }
}
int main(int argc, char** argv) {
    need(argc == 2, "provide fonts");
    cre_view* fonts = nullptr;
    need(cre_create(&fonts) == CRE_OK && cre_set_font_dir(fonts, argv[1]) == CRE_OK, "fonts");
    char directory[] = "/tmp/inkhub-css-text-XXXXXX";
    need(mkdtemp(directory) != nullptr, "temporary directory");
    std::vector<std::string> files;
    auto write = [&](const std::string& name, std::string data) {
        std::string path = std::string(directory) + "/" + name;
        FILE* file = std::fopen(path.c_str(), "wb"); need(file != nullptr, "open fixture");
        need(std::fwrite(data.data(), 1, data.size(), file) == data.size(), "write fixture");
        need(std::fclose(file) == 0, "close fixture"); files.push_back(path);
    };
    // Populate resource names before opening the directory container.
    for (const char* name : {"main.css", "missing.css", "empty.css", "large.css", "cycle-a.css", "cycle-b.css"}) write(name, " ");
    for (int i=0; i<10; ++i) write("part" + std::to_string(i) + ".css", " ");
    for (int i=0; i<10; ++i) write("encoding" + std::to_string(i) + ".css", " ");
    {
        ldomDocument doc;
        LVContainerRef container = LVOpenDirectory(Utf8ToUnicode(directory).c_str());
        need(!container.isNull(), "fixture container");
        doc.setContainer(container);
        // A directory provides a controllable resource source for an EPUB document.
        doc.getProps()->setInt(DOC_PROP_FILE_FORMAT_ID, doc_format_epub);
        lString32 text;
        write("main.css", "p{color:red}");
        bool first = doc.readStylesheetText(U"main.css", text);
        if (!first || !text.startsWith(U"p{color:red}")) std::fprintf(stderr, "initial resource read: ok=%d chars=%d text=%s\n", first, text.length(), UnicodeToUtf8(text).c_str());
        need(first && text.startsWith(U"p{color:red}"), "initial read");
        need(text == U"p{color:red}", "short CSS decoded exactly");
        doc.getStyleSheet()->clear();
        need(doc.parseStyleSheet(U"main.css"), "short linked CSS compiles");
        LVStyleSheet reference(&doc);
        reference.parse("p{color:red}");
        need(doc.getStyleSheet()->getHash() == reference.getHash(), "short linked rule matches inline parser");
        lString32 firstText = text;
        unsigned hits = doc.stylesheetTextHits();
        need(doc.readStylesheetText(U"main.css", text) && text == firstText && doc.stylesheetTextHits() == hits + 1, "cache hit");
        write("main.css", "p{color:blue}");
        doc.setContainer(container);
        need(doc.stylesheetTextChars() == 0, "container clears text");
        need(doc.readStylesheetText(U"main.css", text) && text.startsWith(U"p{color:blue}"), "new container read");
        write("main.css", "p{color:green}");
        doc.clear();
        need(doc.readStylesheetText(U"main.css", text) && text.startsWith(U"p{color:green}"), "document clear");
        doc.getProps()->setInt(DOC_PROP_FILE_FORMAT_ID, doc_format_html);
        write("main.css", "p{color:black}");
        need(doc.readStylesheetText(U"main.css", text) && text.startsWith(U"p{color:black}"), "HTML reads fresh text");
        write("main.css", "p{color:white}");
        need(doc.readStylesheetText(U"main.css", text) && text.startsWith(U"p{color:white}"), "HTML stays uncached");
        doc.getProps()->setInt(DOC_PROP_FILE_FORMAT_ID, doc_format_epub);
        std::remove((std::string(directory) + "/missing.css").c_str());
        need(!doc.readStylesheetText(U"missing.css", text) && text.empty(), "missing read");
        write("missing.css", "p{color:red}");
        need(doc.readStylesheetText(U"missing.css", text), "missing files can recover");
        write("empty.css", ""); doc.readStylesheetText(U"empty.css", text);
        write("empty.css", "p{color:blue}");
        need(doc.readStylesheetText(U"empty.css", text) && text.startsWith(U"p{color:blue}"), "empty reads are retried");
        write("large.css", std::string(262145, 'x'));
        size_t before = doc.stylesheetTextChars();
        need(doc.readStylesheetText(U"large.css", text) && text.length() >= 262145, "oversized text supported");
        need(doc.stylesheetTextChars() == before, "oversized text not retained");
        for (int i=0; i<10; ++i) {
            std::string name = "part" + std::to_string(i) + ".css";
            write(name, std::string(40000, 'x'));
            need(doc.readStylesheetText(Utf8ToUnicode(name.c_str()), text), "bounded resource read");
            need(doc.stylesheetTextChars() <= 262144, "total text budget");
        }
        auto utf16 = [](const std::u16string& value, bool little) {
            std::string bytes = little ? std::string("\xff\xfe", 2) : std::string("\xfe\xff", 2);
            for (char16_t c : value) { bytes += char(little ? c & 255 : c >> 8); bytes += char(little ? c >> 8 : c & 255); }
            return bytes;
        };
        std::vector<std::pair<std::string,lString32>> encodings = {
            {"é{}", U"é{}"}, {std::string("\xef\xbb\xbf") + "p{color:red}", U"p{color:red}"},
            {utf16(u"p{}", true), U"p{}"}, {utf16(u"p{}", false), U"p{}"},
            {utf16(u"/*😀*/", true), U"/*😀*/"},
            {std::string("\xff\xfe\0\0p\0\0\0",8), U"p"},
            {std::string("\0\0\xfe\xff\0\0\0p",8), U"p"},
            {"p{color:red}    ", U"p{color:red}    "},
            {"p{color:red}     ", U"p{color:red}     "}
        };
        for (size_t i=0; i<encodings.size(); ++i) {
            std::string name = "encoding" + std::to_string(i) + ".css";
            write(name, encodings[i].first);
            need(doc.readStylesheetText(Utf8ToUnicode(name.c_str()), text) && text == encodings[i].second, "Unicode and 15/16-byte boundary");
        }
        write("encoding9.css", std::string("\xff\xfeX",3));
        need(!doc.readStylesheetText(U"encoding9.css", text), "incomplete UTF-16 code unit rejected");
        // Imports still resolve in the importer and its cycle guard stays active.
        write("cycle-a.css", "@import 'cycle-b.css'; p{color:red}");
        write("cycle-b.css", "@import 'cycle-a.css'; p{font-weight:bold}");
        need(doc.parseStyleSheet(U"cycle-a.css"), "cyclic imports terminate");
        doc.getStyleSheet()->clear();
        hits = doc.stylesheetTextHits();
        need(doc.parseStyleSheet(U"cycle-a.css") && doc.stylesheetTextHits() >= hits + 2, "imports reuse decoded resources");
    }
    for (auto& path : files) std::remove(path.c_str());
    need(rmdir(directory) == 0, "fixture cleanup");
    cre_destroy(fonts);
    std::puts("stylesheet text: reuse, container/document invalidation, mutable HTML, retries, limits and import cycles passed");
}
