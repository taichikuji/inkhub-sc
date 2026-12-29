# libra2-powerd.
#
# Buildroot passes CC, CFLAGS and LDFLAGS on the make command line, and a
# command line assignment beats every += inside a makefile. So the flags this
# file insists on live in their own variable and the caller's are appended to
# it, the same trap fbink.mk documents.

CC ?= cc
CFLAGS ?= -O2
VERSION ?= unknown

ALL_CFLAGS = -std=gnu99 -Wall -Wextra -DLIBRA2_POWERD_VERSION=\"$(VERSION)\" $(CFLAGS)

OBJS = powerd.o powerd_core.o powerd_sysfs.o powerd_idle.o powerd_idle_lock.o powerd_idle_exec.o

all: libra2-powerd

libra2-powerd: $(OBJS)
	$(CC) $(ALL_CFLAGS) -o $@ $(OBJS) $(LDFLAGS)

%.o: %.c powerd_core.h powerd_sysfs.h powerd_input.h powerd_idle.h powerd_idle_lock.h powerd_idle_exec.h
	$(CC) $(ALL_CFLAGS) -c -o $@ $<

clean:
	rm -f $(OBJS) libra2-powerd

.PHONY: all clean
