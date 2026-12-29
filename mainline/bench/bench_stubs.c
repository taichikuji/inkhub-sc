// SPDX-License-Identifier: GPL-2.0+
/*
 * Bench-only link stubs, for docs/kernel-boot-experiments.md's validation.
 *
 * Kobo patched three call sites in the generic parts of their U-Boot tree to
 * call functions that only their own NTX board files define:
 *
 *   common/main.c:74      RC5T619_watchdog(0, 0);
 *   cmd/fastboot.c:89     RC5T619_watchdog(...);
 *   cmd/fastboot.c:91     fastboot_flash_dump_ptn();
 *   arch/arm/imx-common/cpu.c:299  ldo_mode_set(...);
 *
 * The result is that no board target in this tree other than the NTX ones
 * links any more. That matters here because the only i.MX6 board QEMU can
 * emulate is the SABRE Lite, and the whole point of the exercise is to run
 * THIS tree's hush parser rather than some other U-Boot's.
 *
 * These three definitions exist only so the SABRE Lite target links. None of
 * them is on the command-parsing path, and each one shouts if it is ever
 * reached, so a transcript that contains "bench stub" is a transcript to
 * distrust. Nothing here is compiled into anything that could reach a device:
 * scripts/in-container/bench-bootcmd.sh copies them into a throwaway tree.
 */

#include <common.h>

int RC5T619_watchdog(int cmd, int secs)
{
	printf("bench stub: RC5T619_watchdog(%d, %d)\n", cmd, secs);
	return -1;
}

void fastboot_flash_dump_ptn(void)
{
	printf("bench stub: fastboot_flash_dump_ptn()\n");
}

void ldo_mode_set(int ldo_bypass)
{
	printf("bench stub: ldo_mode_set(%d)\n", ldo_bypass);
}
