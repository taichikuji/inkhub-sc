// SPDX-License-Identifier: GPL-2.0
// Passive comparison with Kobo imx6sll-e70k14b00-base.dts, ntx_hwconfig.h
// and the pinned imx6sll-pinfunc.h. Only signed data on stdin. No device I/O.
#include <libfdt.h>
#include <stdio.h>
#include <string.h>

static unsigned char dt[250 * 512] __attribute__((aligned(8)));
static int failed;

static void report(const char *item, int ok)
{
	printf("%s %s\n", item, ok ? "match" : "unconfirmed");
	failed |= !ok;
}

static const fdt32_t *cells(int node, const char *key, int count)
{
	int len;
	const fdt32_t *p = fdt_getprop(dt, node, key, &len);

	return p && len == count * 4 ? p : NULL;
}

static int value(int node, const char *key, unsigned int expected)
{
	const fdt32_t *p = cells(node, key, 1);

	return p && fdt32_to_cpu(*p) == expected;
}

static int address(int node, unsigned int addr)
{
	const fdt32_t *p = cells(node, "reg", 2);

	return p && fdt32_to_cpu(*p) == addr;
}

static int host(const char *marker, unsigned int addr)
{
	int n = -1, found = -1;

	while ((n = fdt_next_node(dt, n, NULL)) >= 0) {
		if (!fdt_getprop(dt, n, marker, NULL))
			continue;
		if (found >= 0 || !address(n, addr) ||
		    fdt_stringlist_search(dt, n, "status", "okay") != 0 ||
		    fdt_stringlist_search(dt, n, "pinctrl-names", "default") != 0)
			return -1;
		found = n;
	}
	return found;
}

static int gpio(int node, const char *name, int bank, int pin, int low)
{
	const fdt32_t *p = cells(node, name, 3);

	return p && address(fdt_node_offset_by_phandle(dt, fdt32_to_cpu(p[0])),
			    0x209c000 + (bank - 1) * 0x4000) &&
		fdt32_to_cpu(p[1]) == pin && fdt32_to_cpu(p[2]) == low;
}

// Compare every cell of the referenced default groups, including daisy inputs.
static int pads(int node, int groups, int index, const unsigned int *mux,
		int count, unsigned int mode, unsigned int config)
{
	const fdt32_t *handles = cells(node, "pinctrl-0", groups);
	if (!handles)
		return 0;
	int group = fdt_node_offset_by_phandle(dt, fdt32_to_cpu(handles[index]));
	const fdt32_t *p = cells(group, "fsl,pins", count * 6);
	if (!p)
		return 0;
	for (int i = 0; i < count; i++, p += 6)
		if (fdt32_to_cpu(p[0]) != mux[i] || fdt32_to_cpu(p[1]) != mux[i]+0x2c8 ||
		    fdt32_to_cpu(p[2]) != (mux[i] == 0x110 ? 0x748 : 0) ||
		    fdt32_to_cpu(p[3]) != mode || p[4] || fdt32_to_cpu(p[5]) != config)
			return 0;
	return 1;
}

static int bus_pads(int bus, int light)
{
	static const unsigned int ricoh[] = {
		0x18, 0x2e0, 0x68c, 1, 0, 0x4001f8b1,
		0x1c, 0x2e4, 0x690, 1, 0, 0x4001f8b1
	};
	static const unsigned int lamp[] = {
		0x19c, 0x464, 0x67c, 0, 0, 0x4001f8b1,
		0x1a0, 0x468, 0x680, 0, 0, 0x4001f8b1
	};
	const unsigned int *pins = light ? lamp : ricoh;
	const fdt32_t *refs = cells(bus, "pinctrl-0", 3);
	if (!refs || !value(bus, "clock-frequency", 100000) ||
	    fdt_stringlist_search(dt, bus, "status", "okay") != 0 ||
	    fdt_stringlist_search(dt, bus, "pinctrl-names", "default") != 0)
		return 0;
	int group = fdt_node_offset_by_phandle(dt, fdt32_to_cpu(refs[0]));
	const fdt32_t *p = cells(group, "fsl,pins", 12);
	for (int i = 0; i < 12; i++)
		if (!p || fdt32_to_cpu(p[i]) != pins[i])
			return 0;
	return 1;
}

int main(int argc, char **argv)
{
	static const unsigned int sd[] = {0x224,0x220,0x228,0x22c,0x230,0x234};
	static const unsigned int wifi[] = {0x21c,0x214,0x218}, bt[] = {0x1d4,0x1d8};
	static const unsigned int uart[] = {0x108,0x10c,0x110,0x114};
	unsigned char hw[1024];

	if (fread(hw, 1, sizeof(hw), stdin) != sizeof(hw) ||
	    memcmp(hw, "HW CONFIG ", 10) || hw[15] < 45 ||
	    hw[16] != 101 || hw[43] != 10 || hw[57] || hw[58] != 1 || hw[60] != 1 ||
	    fread(dt, 1, sizeof(dt), stdin) != sizeof(dt) || getchar() != EOF ||
	    fdt_check_header(dt) || fdt_totalsize(dt) > sizeof(dt)) {
		fputs("Invalid B identity or DT slot\n", stderr);
		return 1;
	}
	int pmic = fdt_node_offset_by_compatible(dt, -1, "ricoh,ricoh619");
	report("Ricoh IRQ/charge/battery-low", pmic >= 0 && value(pmic, "reg", 0x32) &&
	       address(fdt_parent_offset(dt, pmic), 0x21a8000) &&
	       gpio(pmic, "gpios", 4, 19, 1) && gpio(pmic, "gpio_chg", 4, 20, 1) &&
	       gpio(pmic, "gpio_bat_low", 3, 28, 1));
	if (argc > 1) {
		if (argc != 2 || strcmp(argv[1], "power"))
			return 1;
		static const unsigned int enable[] = {0xf0, 0x1dc};
		int lm = fdt_node_offset_by_compatible(dt, -1, "ti,lm3630a_bl");
		int bus = lm < 0 ? -1 : fdt_parent_offset(dt, lm);
		int match = bus >= 0 && address(bus, 0x21a0000) && value(lm, "reg", 0x36) &&
			bus_pads(bus, 1) && pads(bus, 3, 2, enable, 2, 5, 0x10059);
		printf("LM3630A stock I2C1 and enable pads %s (DT only)\n",
		       match ? "match" : "unconfirmed");
		report("Ricoh I2C3 100 kHz", !failed && bus_pads(fdt_parent_offset(dt, pmic), 0));
		return failed;
	}
	printf("HWCONFIG bWifi=%u bBT=%u\n", hw[20], hw[21]);
	// U-Boot common/ntx_hw.c and ntx_comm.c. Only named branch bits.
	if (hw[15] >= 64)
		printf("Boot flags touch=%u alternate_reset=%u ISD_light=%u active_high=%u FL_PWM=%u\n",
		       hw[24], hw[79] & 1, hw[52] & 1, (hw[52] >> 2) & 1, hw[61]);
	else
		puts("Boot flags unavailable");
	report("Kobo shared control branch", hw[20] == 11 || hw[20] == 12 || hw[20] == 14);
	int mmc = host("wifi-host", 0x2198000);
	int serial = host("fsl,bt-port-host", 0x2024000);
	int rail = fdt_path_offset(dt, "/regulators/wifi_regulator");

	report("USDHC3 SDIO", mmc >= 0 && value(mmc, "bus-width", 4) &&
	       pads(mmc, 3, 0, sd, 6, 0, 0x11059));
	report("Shared supply declaration", rail >= 0 && fdt_get_phandle(dt, rail) &&
	       value(mmc, "vmmc-supply", fdt_get_phandle(dt, rail)) &&
	       value(rail, "regulator-min-microvolt", 3000000) &&
	       value(rail, "regulator-max-microvolt", 3000000) &&
	       fdt_getprop(dt, rail, "gpio-open-drain", NULL));
	report("WiFi power/DIS/INT", gpio(rail, "wifipwr-gpio", 4, 29, 0) &&
	       gpio(rail, "wifidis-gpio", 5, 0, 0) && gpio(rail, "wifiint-gpio", 4, 31, 0) &&
	       pads(mmc, 3, 1, wifi, 3, 5, 0x10059));
	report("BT DIS/INT", gpio(rail, "btdis-gpio", 5, 11, 0) &&
	       gpio(rail, "btint-gpio", 5, 8, 0) && pads(mmc, 3, 2, bt, 2, 5, 0x10059));
	report("UART2 RTS/CTS", serial >= 0 && fdt_getprop(dt, serial, "fsl,uart-has-rtscts", NULL) &&
	       !fdt_getprop(dt, serial, "fsl,dte-mode", NULL) && pads(serial, 1, 0, uart, 4, 4, 0x1b0b1));
	puts("Passive comparison only. No radio or power control.");
	return failed;
}
