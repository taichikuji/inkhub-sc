# libra2-orientd.
#
# Buildroot passes CC, CFLAGS and LDFLAGS on the make command line, and a
# command line assignment beats every += inside a makefile. So the flags this
# file insists on live in their own variable and the caller's are appended to
# it, the same trap libra2-powerd's makefile and fbink.mk both document.

CC ?= cc
CFLAGS ?= -O2
VERSION ?= unknown

ALL_CFLAGS = -std=gnu99 -Wall -Wextra -DLIBRA2_ORIENTD_VERSION=\"$(VERSION)\" $(CFLAGS)

# -lm for sqrt and sin in the classifier. Harmless where libm is part of libc
# (musl, which is what this rootfs is built with) and required where it is not,
# so it is said rather than depended on.
LIBS = -lm

OBJS = orientd.o orientd_core.o orientd_sysfs.o

all: libra2-orientd

libra2-orientd: $(OBJS)
	$(CC) $(ALL_CFLAGS) -o $@ $(OBJS) $(LDFLAGS) $(LIBS)

%.o: %.c orientd_core.h orientd_sysfs.h
	$(CC) $(ALL_CFLAGS) -c -o $@ $<

clean:
	rm -f $(OBJS) libra2-orientd

.PHONY: all clean
