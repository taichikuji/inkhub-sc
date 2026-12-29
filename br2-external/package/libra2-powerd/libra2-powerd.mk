################################################################################
#
# libra2-powerd
#
# Built from source in this repository rather than downloaded, so the site
# method is "local" and Buildroot rsyncs src/ into its own build directory.
# That keeps Buildroot's out-of-tree rule intact: nothing is compiled inside
# the repository working copy.
#
################################################################################

# 0.3.0 in round 7f, and the bump is not cosmetic: the option set changed
# (-F went with the fbink draw, -w and -L arrived with the state file and the
# signal) and screen_row left the config schema. A field session identifies the
# binary with "libra2-powerd -V", so two builds that take different arguments
# must not answer with the same number.
#
# 0.4.0 in round 14, for the same rule and a stronger reason: the command line
# grew a VERB. "libra2-powerd sleep" is a thing 0.3.0 would have rejected as an
# unexpected argument, SIGUSR1 means sleep now where it used to mean nothing,
# and cover_sleeps joined the config schema. A field session that asks -V has
# to be able to tell those two binaries apart.
# 0.5.0 in round 14d, and again it is the command line and the schema rather
# than the behaviour. Two more verbs, "activity" and "reload", which 0.4.0
# would have rejected as unexpected arguments; SIGCONT means "somebody is
# here" where it used to mean nothing; -U arrived; power_off_minutes joined the
# config schema and the word "never" joined the values idle_minutes takes. A
# field session that asks -V has to be able to tell those two binaries apart.
# 0.5.1 in round 14g, and this one is the BEHAVIOUR rather than the command
# line: the option set, the verbs and the config schema are all unchanged.
# KEY_POWER2 exists now (mainline patch 0031 puts the BD71828's own mid push on
# it), the daemon treats it as activity and nothing else, and it drops a
# KEY_POWER arriving within PD_MIDPUSH_TAIL_MS of one. A 0.5.0 binary on an
# image with patch 0031 in it would queue a sleep on the way to a power off if
# the chip ever sent a trailing short push, and would answer -V identically
# while doing it. The version is what a field session has to tell them apart.
# The image must be rebuilt for this to mean anything: tests/47-power.sh fails
# when the daemon in rootfs.tar is older than the source it came from.
# 0.6.0 in round 14i, and it is a minor rather than a patch because the daemon
# now runs a different command. Every sleep it can arm an alarm for is asked
# for as "pm suspend --wake-in N", where N is the seconds left of
# power_off_minutes, so the device wakes itself at the power-off deadline and
# switches off while the reader is away instead of at their next press. A 0.5.1
# binary on the same image would sleep with no alarm and behave as it always
# did, which is exactly the pair a field session has to tell apart. Two rules
# came with it: nothing is armed while the device is on a cable, because the
# power off does not fire there, and an alarm wake that finds nothing to do
# goes straight back to sleep rather than standing awake for idle_minutes
# (PD_SUSPEND_ALARM). The option set and the config schema are unchanged, and
# the sleep is still mem: it is pm that stopped forcing standby for --wake-in,
# because both RTCs were measured ending a mem suspend on this kernel
# (docs/power/sleep.md 15). The image must be rebuilt for this to mean
# anything, for the reason above.
# 0.6.1 in round 14i-2, and it is a patch because nothing new is asked of pm:
# it is one decision that used to end a pass and now carries on into the next
# timer. On build 317 a device left on the charger past power_off_minutes
# decided "a power off is due but held off by external power" on every poll
# from then on, never reached the idle sleep that was due underneath it, stood
# awake on the cable for as long as it was left there, and switched off the
# moment the cable came out. A 0.6.0 binary on the same image does that; a
# 0.6.1 one sleeps on the idle timer instead, with no alarm armed, because
# the power off still does not fire on a cable.
# The cable is the only hold that falls through: the nosuspend hook file, the
# shared card and an ssh session hold both timers and go on holding both. The
# option set, the verbs and the config schema are unchanged. The image must be
# rebuilt for this to mean anything, for the reason above.
# 0.6.2: shared sleep deadline, bounded clock sampling and ARM PID parsing.
# Round 68 caches supply identities while keeping each reading fresh.
LIBRA2_POWERD_VERSION = 0.6.3
LIBRA2_POWERD_SITE = $(BR2_EXTERNAL_KOBO_LIBRA2_PATH)/package/libra2-powerd/src
LIBRA2_POWERD_SITE_METHOD = local
LIBRA2_POWERD_LICENSE = GPL-3.0+
LIBRA2_POWERD_LICENSE_FILES = COPYING

# -static explicitly as well as through the toolchain wrapper. The defconfig
# sets BR2_STATIC_LIBS, which already puts -static in TARGET_CFLAGS, but the
# rootfs has no dynamic loader at all and tests/47-power.sh asserts "statically
# linked" on the built binary, so it is said here too rather than depended on.
define LIBRA2_POWERD_BUILD_CMDS
	$(TARGET_MAKE_ENV) $(MAKE) -C $(@D) \
		CC="$(TARGET_CC)" \
		CFLAGS="$(TARGET_CFLAGS) -static" \
		LDFLAGS="$(TARGET_LDFLAGS) -static" \
		VERSION="$(LIBRA2_POWERD_VERSION)"
endef

define LIBRA2_POWERD_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/libra2-powerd \
		$(TARGET_DIR)/usr/sbin/libra2-powerd
endef

$(eval $(generic-package))
