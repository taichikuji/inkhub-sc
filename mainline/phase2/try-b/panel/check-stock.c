// SPDX-License-Identifier: GPL-2.0
// Validate only the signed, fixed-size DT slot. No device or register access.
#include <libfdt.h>
#include <stdio.h>
#include <stdlib.h>

static unsigned char dt[250 * 512] __attribute__((aligned(8)));

static void require(int ok, const char *why)
{
	if (!ok) {
		fprintf(stderr, "Panel refused: %s\n", why);
		exit(1);
	}
}

static const fdt32_t *cells(int node, const char *name, int n)
{
	int size;
	const fdt32_t *v = fdt_getprop(dt, node, name, &size);

	require(v && size == 4*n, name);
	return v;
}

static void active_pad(int bus)
{
	int len, i, j, found = 0;
	const fdt32_t *handles = fdt_getprop(dt, bus, "pinctrl-0", &len);

	require(fdt_stringlist_search(dt, bus, "pinctrl-names", "default") == 0 &&
		handles && len > 0 && len % 4 == 0, "I2C2 default");
	for (i = 0; i < len/4; i++) {
		int n, group = fdt_node_offset_by_phandle(dt, fdt32_to_cpu(handles[i]));
		const fdt32_t *pins = fdt_getprop(dt, group, "fsl,pins", &n);

		require(pins && n > 0 && n % 24 == 0, "pin group");
		for (j = 0; j < n/4; j += 6) {
			const fdt32_t *p = pins + j;
			if (fdt32_to_cpu(p[0]) != 0xfc)
				continue;
			require(fdt32_to_cpu(p[1]) == 0x3c4 && !p[2] &&
				fdt32_to_cpu(p[3]) == 5 && !p[4] &&
				fdt32_to_cpu(p[5]) == 0x17059, "GPIO2_13");
			found++;
		}
	}
	require(found == 1, "unique PGOOD pad");
}

static void light_pins(void)
{
	int n = fdt_node_offset_by_compatible(dt, -1, "ti,lm3630a_bl");
	const fdt32_t *g;

	require(n > 0 && fdt32_to_cpu(*cells(n, "reg", 1)) == 0x36 &&
		fdt32_to_cpu(*cells(fdt_parent_offset(dt, n), "reg", 2)) == 0x21a0000,
		"LM3630A address");
	g = cells(n, "gpios", 3);
	require(fdt32_to_cpu(*cells(fdt_node_offset_by_phandle(dt, fdt32_to_cpu(g[0])),
				    "reg", 2)) == 0x20a0000 &&
		fdt32_to_cpu(g[1]) == 10 && !g[2], "HWEN");
	g = cells(n, "pwron", 3);
	require(fdt32_to_cpu(*cells(fdt_node_offset_by_phandle(dt, fdt32_to_cpu(g[0])),
				    "reg", 2)) == 0x20ac000 &&
		fdt32_to_cpu(g[1]) == 13 && !g[2], "FL_POWER_ON");
	puts("Stock LM3630A bus and pins verified");
}

int main(int argc, char **argv)
{
	static const struct { const char *name; unsigned int value; } fields[] = {
		{"on_delay1", 2}, {"on_delay2", 2}, {"on_delay3", 2}, {"on_delay4", 2},
		{"VLDO", 3}, {"VPDD", 2}, {"vddh_ext", 0}, {"vpdd_len", 5},
		{"vp_ext", 1}, {"vee_ext", 1},
		{"gpio_pmic_pwrgood", 13}, {"gpio_pmic_powerup", 8},
		{"gpio_pmic_pwrall", 14}, {"gpio_pmic_vcom_ctrl", 3}
	};
	int sy, bus;
	unsigned int i;

	require(fread(dt, 1, sizeof(dt), stdin) == sizeof(dt) && !fdt_check_header(dt)
		&& fdt_totalsize(dt) <= sizeof(dt), "DT slot");
	if (argc == 2 && !strcmp(argv[1], "light"))
		light_pins();
	sy = fdt_node_offset_by_compatible(dt, -1, "Silergy,sy7636");
	require(sy > 0 && fdt32_to_cpu(*cells(sy, "reg", 1)) == 0x62, "SY7636");
	bus = fdt_parent_offset(dt, sy);
	require(fdt32_to_cpu(*cells(bus, "reg", 2)) == 0x21a4000, "I2C2");
	active_pad(bus);
	for (i = 0; i < sizeof(fields)/sizeof(fields[0]); i++) {
		const char *key = fields[i].name;
		if (strncmp(key, "gpio_", 5)) {
			require(fdt32_to_cpu(*cells(sy, key, 1)) == fields[i].value, key);
		} else {
			const fdt32_t *g = cells(sy, key, 3);
			int bank = fdt_node_offset_by_phandle(dt, fdt32_to_cpu(g[0]));
			require(fdt32_to_cpu(*cells(bank, "reg", 2)) == 0x20a0000 &&
				fdt32_to_cpu(g[1]) == fields[i].value && !g[2], key);
		}
	}
	puts("Stock SY7636 B00 and active GPIO2_13 verified");
	return 0;
}
