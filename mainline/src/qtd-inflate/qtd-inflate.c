/*
 * qtd-inflate - take one font out of the container Kobo keeps it in.
 *
 * WHY THIS EXISTS. Round 45 harvested the reading faces off a stock Kobo's own
 * system partition and put them on the card, and the reader refused every one
 * of them: their first four bytes are 0x51544400, which is not a font. Forty
 * of the forty-five files in
 * /usr/local/Trolltech/QtEmbedded-4.6.2-arm/lib/fonts/ are a container, not a
 * font, and it is a small one:
 *
 *   offset 0   the bytes 'Q' 'T' 'D' and a zero
 *   offset 4   three bytes, big endian, the length of the plain font
 *   offset 7   a zlib stream (78 da on every file measured), which inflates
 *              to exactly that many bytes
 *
 * georgia.ttf is 81,555 bytes in the container and 135,532 out of it. The
 * other five files begin QTE and are something else; they are the CJK faces
 * and this does not touch them.
 *
 * WHY IT IS A C PROGRAM AND NOT A LINE OF SHELL. The harvest runs at exactly
 * two moments, and both of them are on the device: stage 1 of
 * installer/flash-rootfs.sh, under the stock Kobo busybox, and the RAM-booted
 * backup pass of a browser install, under ours. Neither busybox has a zlib
 * inflater in it - gunzip reads a gzip wrapper and this is a zlib one - and
 * neither environment has python. So the inflater is carried, and it is
 * carried as a static binary in the installer payload and in the backup
 * image's initramfs.
 *
 * THE INFLATE ITSELF IS NOT OURS. It is puff.c, Mark Adler's own reference
 * implementation of RFC 1951, taken byte for byte out of the zlib 1.3.1
 * release this build already pins (contrib/puff/puff.c, sha256
 * 5b9d75aeb5baf3575415bc6ade3f2a02e50b6b971b3f8b4fda2b03543bc6e52f). It is
 * here rather than -lz because the build container carries no zlib for the
 * cross toolchain and none for its own, and because puff needs neither: it
 * allocates nothing, it reads a raw deflate stream, and it takes the output
 * size as an argument, which is the very number the container declares. See
 * NOTICE.
 *
 * NOTHING HERE GUESSES. The zlib header is checked, the inflated length is
 * checked against the length the container declares, and the Adler-32 at the
 * end of the stream is checked against the bytes that came out. A file that
 * fails any of those is a sentence on stderr and a non-zero exit, and the
 * harvest leaves that font behind rather than putting a broken one on the
 * card.
 *
 * usage:
 *   qtd-inflate --kind FILE     print what FILE is and how big the font in it
 *                               is, as two words: "qtd 135532", "font 4204",
 *                               "qte 8380", or the first four bytes as
 *                               "0x51544500 8380" for anything else.
 *   qtd-inflate FILE OUT        inflate the container FILE into OUT.
 *   qtd-inflate --version       the version and nothing else.
 */

#include <errno.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "puff.h"

#define QTD_INFLATE_VERSION "1.0.0"

/* The container's header: the magic, the three length bytes, and then the
 * zlib stream. */
#define QTD_HEADER 7
/* A zlib stream is at least a two byte header and a four byte Adler-32. */
#define ZLIB_MINIMUM 6
/* Three bytes of length, so this is the largest font a container can hold.
 * It is the format's own bound and not a cap this program invented. */
#define QTD_MAX_PLAIN 0xffffffUL

static const char *self = "qtd-inflate";

static void say_error(const char *fmt, ...) __attribute__((format(printf, 1, 2)));

static void say_error(const char *fmt, ...) {
    va_list ap;
    fprintf(stderr, "%s: ", self);
    va_start(ap, fmt);
    vfprintf(stderr, fmt, ap);
    va_end(ap);
    fputc('\n', stderr);
}

/* The whole file in memory. The largest of these is a font: georgia.ttf is
 * 135 KB out of its container and the biggest face on a stock Libra 2 is under
 * a megabyte, so reading it whole costs nothing worth a streaming read. */
static unsigned char *read_whole(const char *path, unsigned long *len) {
    FILE *f = fopen(path, "rb");
    unsigned char *buf;
    long size;
    size_t got;

    if (!f) {
        say_error("cannot open %s: %s", path, strerror(errno));
        return NULL;
    }
    if (fseek(f, 0, SEEK_END) != 0 || (size = ftell(f)) < 0 ||
        fseek(f, 0, SEEK_SET) != 0) {
        say_error("cannot measure %s: %s", path, strerror(errno));
        fclose(f);
        return NULL;
    }
    buf = malloc((size_t)size + 1);
    if (!buf) {
        say_error("cannot hold %ld bytes of %s in memory", size, path);
        fclose(f);
        return NULL;
    }
    got = fread(buf, 1, (size_t)size, f);
    if (got != (size_t)size) {
        say_error("read %lu of the %ld bytes of %s", (unsigned long)got, size, path);
        free(buf);
        fclose(f);
        return NULL;
    }
    fclose(f);
    *len = (unsigned long)size;
    return buf;
}

static unsigned long be24(const unsigned char *b) {
    return ((unsigned long)b[0] << 16) | ((unsigned long)b[1] << 8) | (unsigned long)b[2];
}

static unsigned long be32(const unsigned char *b) {
    return ((unsigned long)b[0] << 24) | ((unsigned long)b[1] << 16) |
           ((unsigned long)b[2] << 8) | (unsigned long)b[3];
}

/* Adler-32 of what came out, which is the number the zlib stream ends with.
 * RFC 1950 section 9, and it is nine lines rather than a library. */
static unsigned long adler32_of(const unsigned char *data, unsigned long len) {
    unsigned long a = 1, b = 0, i;
    for (i = 0; i < len; i++) {
        a = (a + data[i]) % 65521UL;
        b = (b + a) % 65521UL;
    }
    return (b << 16) | a;
}

/* Is this a font the reader would open? The four magics src/reader/fonts.rs
 * takes: TrueType outlines, PostScript outlines, a collection, and the old
 * Mac 'true'. A file with one of these is already a font and the harvest
 * copies it as it is. */
static int is_font_magic(unsigned long magic) {
    return magic == 0x00010000UL || magic == 0x4f54544fUL /* OTTO */ ||
           magic == 0x74746366UL /* ttcf */ || magic == 0x74727565UL /* true */;
}

static int kind_of(const char *path) {
    unsigned long len = 0, magic;
    unsigned char *buf = read_whole(path, &len);
    if (!buf)
        return 1;
    if (len < 4) {
        say_error("%s is %lu bytes, which is too short to be a font or a container", path, len);
        free(buf);
        return 1;
    }
    magic = be32(buf);
    if (magic == 0x51544400UL /* QTD\0 */) {
        if (len < QTD_HEADER + ZLIB_MINIMUM) {
            say_error("%s says it is a QTD container and is only %lu bytes", path, len);
            free(buf);
            return 1;
        }
        printf("qtd %lu\n", be24(buf + 4));
    } else if (magic == 0x51544500UL /* QTE\0 */) {
        printf("qte %lu\n", len);
    } else if (is_font_magic(magic)) {
        printf("font %lu\n", len);
    } else {
        printf("0x%08lx %lu\n", magic, len);
    }
    free(buf);
    return 0;
}

static int inflate_file(const char *path, const char *out) {
    unsigned long len = 0, magic, declared, sourcelen, destlen, trailer, sum;
    unsigned char *buf, *plain;
    FILE *f;
    int rc;

    buf = read_whole(path, &len);
    if (!buf)
        return 1;
    if (len < QTD_HEADER + ZLIB_MINIMUM) {
        say_error("%s is %lu bytes, which is too short to be a QTD container", path, len);
        free(buf);
        return 1;
    }
    magic = be32(buf);
    if (magic != 0x51544400UL) {
        say_error("%s does not begin QTD: its first four bytes are 0x%08lx", path, magic);
        free(buf);
        return 1;
    }
    declared = be24(buf + 4);
    if (declared == 0 || declared > QTD_MAX_PLAIN) {
        say_error("%s says the font in it is %lu bytes", path, declared);
        free(buf);
        return 1;
    }
    /* RFC 1950: the low nibble is the compression method and 8 is deflate,
     * the two header bytes read as a big endian number are a multiple of 31,
     * and bit 5 of the second says a preset dictionary follows, which zlib's
     * own deflate never writes and this cannot supply. */
    if ((buf[QTD_HEADER] & 0x0f) != 8 ||
        ((unsigned long)buf[QTD_HEADER] * 256 + buf[QTD_HEADER + 1]) % 31 != 0 ||
        (buf[QTD_HEADER + 1] & 0x20) != 0x00) {
        say_error("%s carries no zlib stream at offset %d: the two bytes there are 0x%02x 0x%02x",
                  path, QTD_HEADER, buf[QTD_HEADER], buf[QTD_HEADER + 1]);
        free(buf);
        return 1;
    }
    plain = malloc((size_t)declared);
    if (!plain) {
        say_error("cannot hold the %lu bytes of font in %s", declared, path);
        free(buf);
        return 1;
    }
    destlen = declared;
    sourcelen = len - (QTD_HEADER + 2);
    rc = puff(plain, &destlen, buf + QTD_HEADER + 2, &sourcelen);
    if (rc != 0) {
        say_error("the stream in %s would not inflate: puff returned %d (%s)", path, rc,
                  rc == 1 ? "the font is bigger than the container says"
                          : rc == 2 ? "the stream ends in the middle"
                                    : "the stream is not deflate data");
        free(plain);
        free(buf);
        return 1;
    }
    if (destlen != declared) {
        say_error("%s says the font in it is %lu bytes and %lu came out", path, declared, destlen);
        free(plain);
        free(buf);
        return 1;
    }
    /* puff leaves sourcelen at the number of input bytes it read, so the
     * Adler-32 is the four bytes after them and there is no searching. */
    if (QTD_HEADER + 2 + sourcelen + 4 > len) {
        say_error("the stream in %s ends with no Adler-32 after it", path);
        free(plain);
        free(buf);
        return 1;
    }
    trailer = be32(buf + QTD_HEADER + 2 + sourcelen);
    sum = adler32_of(plain, destlen);
    if (trailer != sum) {
        say_error("the font out of %s checks as 0x%08lx and the container says 0x%08lx", path, sum,
                  trailer);
        free(plain);
        free(buf);
        return 1;
    }
    f = fopen(out, "wb");
    if (!f) {
        say_error("cannot write %s: %s", out, strerror(errno));
        free(plain);
        free(buf);
        return 1;
    }
    if (fwrite(plain, 1, (size_t)destlen, f) != (size_t)destlen || fflush(f) != 0) {
        say_error("cannot write the %lu bytes of %s: %s", destlen, out, strerror(errno));
        fclose(f);
        free(plain);
        free(buf);
        return 1;
    }
    if (fclose(f) != 0) {
        say_error("cannot close %s: %s", out, strerror(errno));
        free(plain);
        free(buf);
        return 1;
    }
    free(plain);
    free(buf);
    return 0;
}

static void usage(FILE *to) {
    fprintf(to,
            "usage: qtd-inflate --kind FILE     what FILE is, and how many bytes of font\n"
            "                                   are in it: \"qtd N\", \"font N\", \"qte N\",\n"
            "                                   or its first four bytes as \"0xNNNNNNNN N\"\n"
            "       qtd-inflate FILE OUT        inflate the QTD container FILE into OUT\n"
            "       qtd-inflate --version       the version and nothing else\n");
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "--version") == 0) {
        printf("%s\n", QTD_INFLATE_VERSION);
        return 0;
    }
    if (argc == 2 && (strcmp(argv[1], "-h") == 0 || strcmp(argv[1], "--help") == 0)) {
        usage(stdout);
        return 0;
    }
    if (argc == 3 && strcmp(argv[1], "--kind") == 0)
        return kind_of(argv[2]);
    if (argc == 3)
        return inflate_file(argv[1], argv[2]);
    usage(stderr);
    return 2;
}
