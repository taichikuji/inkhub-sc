// SPDX-License-Identifier: GPL-2.0
// Gated one-shot diagnostic or bounded RAM UI, selected by the B DT.
// Timings and external-WB format: InkHub imx6sll-kobo-libra2.dts,
// mxc-epdc/epdc_hw.c, epdc_update.c (Andreas Kemnade, Freescale, NXP).
#include <linux/clk.h>
#include <linux/dma-mapping.h>
#include <linux/firmware.h>
#include <linux/i2c.h>
#include <linux/iopoll.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>
#include <linux/unaligned.h>
#include "mxc_epdc.h"
#define ONESHOT
#include "sy7636-b.c"

static const int wb_field1 = -1, wb_field2 = -1;
#include "settings.h"

#define WIDTH 1680
#define HEIGHT 1264
#define PIXELS (WIDTH * HEIGHT)
#define BINS 14

#include "ui-fb.h"

struct trial {
	struct ui_fb fb;
	struct sy_b sy;
	struct gpio_desc *input, *en;
	struct mxc_epdc ep;
	u8 bounds[BINS];
	atomic_t used; /* 0 ready, 1 attempted, 2 complete and powered off */
};

static int calibration(struct trial *t)
{
	struct device *dev = t->ep.drm.dev;
	const struct firmware *fw;
	const u8 *w;
	u32 size;
	int ret = request_firmware_direct(&fw, "b-hw", dev);

	if (ret)
		return ret;
	if (fw->size == 1024 && !memcmp(fw->data, "HW CONFIG ", 10) &&
	    fw->data[15] >= 45 && fw->data[16] == 101 && fw->data[43] == 10 &&
	    !fw->data[57] && fw->data[58] == 1 && fw->data[60] == 1)
		t->sy.unit_sel = -(s16)get_unaligned_be16(fw->data + 55);
	release_firmware(fw);
	if (t->sy.unit_sel < 50 || t->sy.unit_sel > 305)
		return -ERANGE;

	ret = request_firmware_direct(&fw, "b-wave", dev);
	if (ret)
		return ret;
	ret = -EINVAL;
	if (fw->size != 20481 * 512)
		goto out;
	w = fw->data + 512;
	size = get_unaligned_le32(w - 8);
	if (get_unaligned_le64(w - 16) != 0x12345678ffaff5ffULL ||
	    size > fw->size - 512 || size <= 49 + BINS ||
	    w[38] + 1 != BINS || w[37] < 2)
		goto out;
	memcpy(t->bounds, w + 48, BINS);
	t->ep.waveform_advanced = (w[36] & 12) != 0;
	size -= 49 + BINS;
	t->ep.waveform_buffer_virt = dmam_alloc_coherent(dev, size,
			&t->ep.waveform_buffer_phys, GFP_KERNEL);
	if (!t->ep.waveform_buffer_virt) {
		ret = -ENOMEM;
		goto out;
	}
	memcpy(t->ep.waveform_buffer_virt, w + 49 + BINS, size);
	ret = 0;
out:
	release_firmware(fw);
	return ret;
}

#include "cycle.h"

static int present(struct trial *t)
{
	struct device *dev = t->ep.drm.dev;
	struct mxc_epdc *p = &t->ep;
	struct drm_display_mode mode = {
		.clock = 120000, .hdisplay = WIDTH, .hsync_start = WIDTH+200,
		.hsync_end = WIDTH+236, .htotal = WIDTH+260,
		.vdisplay = HEIGHT, .vsync_start = HEIGHT+14,
		.vsync_end = HEIGHT+15, .vtotal = HEIGHT+19,
	};
	u16 *wb;
	int i, ret;

	if (!p->working_buffer_virt) {
		wb = dmam_alloc_coherent(dev, PIXELS * sizeof(*wb), &p->working_buffer_phys,
					 GFP_KERNEL);
		if (!wb)
			return -ENOMEM;
		for (i = 0; i < PIXELS; i++)
			wb[i] = EPDC_EXTWB_IDLE_ENTRY;
		p->working_buffer_virt = (void *)wb;
		p->wb_external = true;
		p->epdc_mem_width = WIDTH;
		p->epdc_mem_height = HEIGHT;
		p->imx_mode = (struct imx_epdc_fb_mode) {
			.vscan_holdoff = 4, .sdoed_width = 10, .sdoed_delay = 20,
			.sdoez_width = 10, .sdoez_delay = 20, .gdclk_hp_offs = 912,
			.gdsp_offs = 611, .gdclk_offs = 59, .num_ce = 1, .sddo_width = 16,
		};
	}
	ret = clk_prepare_enable(p->epdc_clk_axi);
	if (ret)
		return ret;
	ret = clk_prepare_enable(p->epdc_clk_pix);
	if (ret)
		goto axi;
	p->rev = (epdc_read(p, EPDC_VERSION) >> 24) * 10;
	if (p->rev != 30 || clk_get_rate(p->epdc_clk_pix) != 120000000) {
		dev_err(dev, "unsupported controller or pixel clock\n");
		ret = -EINVAL;
		goto pix;
	}
	/* No submit until EPDC_TEMP has been replaced by the live index. */
	ret = epdc_init_settings(p, &mode, 0);
	if (!ret)
		ret = cycle(t, true);
	epdc_write(p, EPDC_CTRL_SET, EPDC_CTRL_CLKGATE);
pix:
	clk_disable_unprepare(p->epdc_clk_pix);
axi:
	clk_disable_unprepare(p->epdc_clk_axi);
	return ret;
}

static int ui_present(struct ui_fb *fb)
{
	return present(container_of(fb, struct trial, fb));
}

static ssize_t refresh_store(struct device *dev, struct device_attribute *attr,
			     const char *buf, size_t count)
{
	struct trial *t = dev_get_drvdata(dev);
	int ret;

	if (!sysfs_streq(buf, "GC16") || atomic_cmpxchg(&t->used, 0, 1))
		return -EPERM;
	ret = present(t);
	if (ret)
		return ret;
	atomic_set(&t->used, 2);
	return count;
}
static ssize_t refresh_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct trial *t = dev_get_drvdata(dev);

	return sysfs_emit(buf, "%d\n", atomic_read(&t->used));
}
static DEVICE_ATTR_RW(refresh);

static int trial_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct device_node *node;
	struct i2c_adapter *bus;
	struct i2c_client *client;
	struct trial *t;
	int ret;
	static const struct regmap_config cfg = {
		.reg_bits = 8, .val_bits = 8, .max_register = 8,
	};

	if (!of_machine_is_compatible("kobo,libra2-b"))
		return -ENODEV;
	t = devm_kzalloc(dev, sizeof(*t), GFP_KERNEL);
	if (!t)
		return -ENOMEM;
	t->ep.drm.dev = dev;
	platform_set_drvdata(pdev, t);
	ret = calibration(t);
	if (ret)
		return dev_err_probe(dev, ret, "unit calibration or waveform rejected\n");
	t->ep.iobase = devm_platform_ioremap_resource(pdev, 0);
	if (IS_ERR(t->ep.iobase))
		return PTR_ERR(t->ep.iobase);
	t->ep.epdc_clk_axi = devm_clk_get(dev, "epdc_axi");
	t->ep.epdc_clk_pix = devm_clk_get(dev, "epdc_pix");
	if (IS_ERR(t->ep.epdc_clk_axi) || IS_ERR(t->ep.epdc_clk_pix))
		return -ENODEV;
	node = of_parse_phandle(dev->of_node, "panel-bus", 0);
	if (!node)
		return -EINVAL;
	bus = of_get_i2c_adapter_by_node(node);
	of_node_put(node);
	if (!bus)
		return -ENODEV;
	client = devm_i2c_new_dummy_device(dev, bus, 0x62);
	i2c_put_adapter(bus);
	if (IS_ERR(client))
		return PTR_ERR(client);
	t->sy.map = devm_regmap_init_i2c(client, &cfg);
	if (IS_ERR(t->sy.map))
		return PTR_ERR(t->sy.map);
	t->sy.pg = devm_gpiod_get(dev, "pgood", GPIOD_IN);
	t->sy.vcom = devm_gpiod_get(dev, "vcom", GPIOD_OUT_LOW);
	t->en = devm_gpiod_get(dev, "enable", GPIOD_OUT_LOW);
	t->input = devm_gpiod_get(dev, "pwrall", GPIOD_OUT_LOW);
	if (IS_ERR(t->sy.pg) || IS_ERR(t->sy.vcom) || IS_ERR(t->en) || IS_ERR(t->input))
		return -EBUSY;
	if (of_property_read_bool(dev->of_node, "inkhub,ram-ui"))
		return ui_register(dev, &t->fb, ui_present);
	ret = cycle(t, false);
	if (ret)
		return ret;
	return device_create_file(dev, &dev_attr_refresh);
}

static void trial_shutdown(struct platform_device *pdev)
{
	struct trial *t = platform_get_drvdata(pdev);

	if (t->fb.present)
		ui_stop(&t->fb);
}

static const struct of_device_id ids[] = {
	{ .compatible = "inkhub,libra2-b-panel-test" }, {}
};
static struct platform_driver trial_driver = {
	.shutdown = trial_shutdown,
	.driver = { .name = "libra-panel", .of_match_table = ids, .suppress_bind_attrs = true },
};
module_platform_driver_probe(trial_driver, trial_probe);
MODULE_DESCRIPTION("E70K10B RAM display diagnostic and UI");
MODULE_LICENSE("GPL");
