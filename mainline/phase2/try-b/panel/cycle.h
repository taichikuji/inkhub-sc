// SPDX-License-Identifier: GPL-2.0
/* Temperature in Celsius per Kobo sy7636_get_temperature. Use an actual
 * bracket in the panel table. No nominal-temperature fallback. */
static int temperature(struct trial *t)
{
	unsigned int raw;
	int i, ret = regmap_read(t->sy.map, 8, &raw);

	if (ret)
		return ret;
	if (raw < 15 || raw > 30)
		return -ERANGE;
	for (i = 0; i + 1 < BINS; i++)
		if ((s8)t->bounds[i] <= (int)raw && raw < t->bounds[i + 1]) {
			dev_info(t->ep.drm.dev, "temperature %u C, range %d\n", raw, i);
			return i;
		}
	return -ERANGE;
}

static int scan(struct trial *t, bool init)
{
	struct mxc_epdc *p = &t->ep;
	u32 lut = init ? 0 : 1;
	u32 mode = init ? 0 : 2;
	unsigned long end;
	int ret;

	ret = power_good(&t->sy, true);
	if (ret || gpiod_get_value_cansleep(t->sy.vcom) != 1 ||
	    read_selector(&t->sy) != (int)t->sy.unit_sel)
		return -EIO;
	epdc_write(p, EPDC_IRQ1_CLEAR, BIT(lut));
	epdc_write(p, EPDC_UPD_ADDR, 0);
	epdc_write(p, EPDC_UPD_STRIDE, 0);
	epdc_write(p, EPDC_UPD_CORD, 0);
	epdc_write(p, EPDC_UPD_SIZE, (HEIGHT << EPDC_UPD_SIZE_HEIGHT_OFFSET) | WIDTH);
	epdc_write(p, EPDC_UPD_FIXED, init ? EPDC_UPD_FIXED_FIXNP_EN |
		   EPDC_UPD_FIXED_FIXCP_EN | 0xffff : 0);
	wmb();
	epdc_write(p, EPDC_UPD_CTRL, EPDC_UPD_CTRL_USE_FIXED | UPDATE_MODE_FULL |
		   (lut << EPDC_UPD_CTRL_LUT_SEL_OFFSET) |
		   (mode << EPDC_UPD_CTRL_WAVEFORM_MODE_OFFSET));
	end = jiffies + msecs_to_jiffies(4000);
	do {
		usleep_range(8000, 10000);
		ret = power_good(&t->sy, true);
		if (ret || gpiod_get_value_cansleep(t->sy.vcom) != 1 ||
		    (epdc_read(p, EPDC_IRQ) & (EPDC_IRQ_TCE_UNDERRUN_IRQ |
				EPDC_IRQ_BUS_ERROR_IRQ | EPDC_IRQ_LUT_COL_IRQ)))
			return -EIO;
		if ((epdc_read(p, EPDC_IRQ1) & BIT(lut)) &&
		    !(epdc_read(p, EPDC_STATUS_LUTS) & BIT(lut))) {
			epdc_write(p, EPDC_IRQ1_CLEAR, BIT(lut));
			dev_info(p->drm.dev, "%s LUT complete\n", init ? "INIT" : "GC16");
			return 0;
		}
	} while (time_before(jiffies, end));
	return -ETIMEDOUT;
}

static int draw(struct trial *t, int index)
{
	struct mxc_epdc *p = &t->ep;
	u16 *wb = (u16 *)p->working_buffer_virt;
	int x, y, ret;

	epdc_write(p, EPDC_TEMP, index);
	ret = bias_on(&t->sy);
	if (ret)
		return ret;
	if (!t->fb.frames) {
		ret = scan(t, true);
		if (ret)
			return ret;
	}
	if (t->fb.next) {
		/* External WB: previous completed gray in CP, requested gray
		 * in NP, LUT 1. INIT makes the first previous frame white. */
		for (x = 0; x < WIDTH * HEIGHT; x++)
			wb[x] = BIT(10) | (t->fb.next[x] << 4) |
				(t->fb.frames ? t->fb.last[x] : 15);
		return scan(t, false);
	}
	/* White to sixteen gray levels. Black border and asymmetric inset. */
	for (y = 0; y < HEIGHT; y++)
		for (x = 0; x < WIDTH; x++) {
			int gray = x * 16 / WIDTH;

			if (x < 16 || x >= WIDTH-16 || y < 16 || y >= HEIGHT-16)
				gray = 0;
			else if (x < 160 && y < 160)
				gray = 15;
			wb[y * WIDTH + x] = BIT(10) | (gray << 4) | 15;
		}
	return scan(t, false);
}

static int cycle(struct trial *t, bool refresh)
{
	struct sy_b *b = &t->sy;
	struct device *dev = t->ep.drm.dev;
	int ret, off, idx;

	ret = gpiod_set_value_cansleep(t->input, 1);
	if (ret)
		goto input_off;
	usleep_range(2000, 3000);
	ret = gpiod_set_value_cansleep(t->en, 1);
	if (ret)
		goto en_off;
	msleep(20);
	if (gpiod_get_value_cansleep(t->input) != 1 ||
	    gpiod_get_value_cansleep(t->en) != 1) {
		ret = -EIO;
		goto en_off;
	}
	ret = configure(b, b->unit_sel);
	if (ret) {
		dev_err(dev, "B00 configuration or idle check failed: %d\n", ret);
		goto en_off;
	}
	ret = display_on(b);
	if (ret) {
		dev_err(dev, "PG or rail check failed: %d\n", ret);
		goto en_off;
	}
	dev_info(dev, "PG high, no faults, calibration readback OK\n");
	idx = temperature(t);
	if (idx < 0)
		dev_err(dev, "temperature check failed: %d\n", idx);
	ret = idx < 0 ? idx : (refresh ? draw(t, idx) : 0);
	off = display_off(b);
	if (off)
		ret = off;
	else
		dev_info(dev, "PG low, no faults\n");
en_off:
	if (gpiod_set_value_cansleep(b->vcom, 0))
		ret = -EIO;
	if (gpiod_set_value_cansleep(t->en, 0))
		ret = -EIO;
	usleep_range(1000, 2000);
input_off:
	if (gpiod_set_value_cansleep(t->input, 0))
		ret = -EIO;
	if (gpiod_get_value_cansleep(t->input) || gpiod_get_value_cansleep(t->en) ||
	    gpiod_get_value_cansleep(b->vcom))
		ret = -EIO;
	dev_info(dev, "%s cycle result %d\n", refresh ? "refresh" : "power", ret);
	return ret;
}
