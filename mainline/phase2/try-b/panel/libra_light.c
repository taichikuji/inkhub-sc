// SPDX-License-Identifier: GPL-2.0
// One explicit, zero-brightness diagnostic. No register or level interface.
#include <linux/module.h>
#include <linux/of.h>
#include <linux/i2c.h>
#include <linux/regmap.h>
#include <linux/gpio/consumer.h>
#include <linux/delay.h>
#include "lm3630-b.h"

struct light {
	struct mutex lock;
	struct lamp hw;
};

static ssize_t state_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct light *l = dev_get_drvdata(dev);
	struct lamp *h = &l->hw;
	int n;

	mutex_lock(&l->lock);
	n = sysfs_emit(buf, "attempted=%d fault=%d hwen=%d power=%d samples=%u\n",
		       h->attempted, h->fault, gpiod_get_value_cansleep(h->enable),
		       gpiod_get_value_cansleep(h->power), h->samples);
	if (h->have_control)
		n += sysfs_emit_at(buf, n, "last CTRL=0x%02x\n", h->control);
	if (h->have_status)
		n += sysfs_emit_at(buf, n, "last INT_STATUS=0x%02x\n", h->status);
	if (h->fault)
		n += sysfs_emit_at(buf, n, "stage=%s op=%s reg=%d expected=%d observed=%d\n",
				   h->stage, h->op, h->reg, h->expected, h->observed);
	mutex_unlock(&l->lock);
	return n;
}

static ssize_t state_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	struct light *l = dev_get_drvdata(dev);
	int ret;

	if (!sysfs_streq(buf, "dark-once"))
		return -EINVAL;
	mutex_lock(&l->lock);
	ret = dark_cycle(&l->hw);
	mutex_unlock(&l->lock);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(state);

static int light_probe(struct i2c_client *client)
{
	static const struct regmap_config cfg = {
		.reg_bits = 8, .val_bits = 8, .max_register = 0x50,
	};
	struct device *dev = &client->dev;
	struct light *l;

	if (!of_machine_is_compatible("kobo,libra2-b") ||
	    client->addr != 0x36 || client->adapter->nr != 0)
		return -ENODEV;
	l = devm_kzalloc(dev, sizeof(*l), GFP_KERNEL);
	if (!l)
		return -ENOMEM;
	l->hw.enable = devm_gpiod_get(dev, "enable", GPIOD_OUT_LOW);
	if (IS_ERR(l->hw.enable))
		return PTR_ERR(l->hw.enable);
	l->hw.power = devm_gpiod_get(dev, "power", GPIOD_OUT_LOW);
	if (IS_ERR(l->hw.power))
		return PTR_ERR(l->hw.power);
	if (cut(&l->hw))
		return -EIO;
	l->hw.map = devm_regmap_init_i2c(client, &cfg);
	if (IS_ERR(l->hw.map))
		return PTR_ERR(l->hw.map);
	mutex_init(&l->lock);
	i2c_set_clientdata(client, l);
	return device_create_file(dev, &dev_attr_state);
}

static void light_shutdown(struct i2c_client *client)
{
	struct light *l = i2c_get_clientdata(client);

	mutex_lock(&l->lock);
	l->hw.attempted = true;
	cut(&l->hw);
	mutex_unlock(&l->lock);
}

static const struct of_device_id ids[] = {
	{ .compatible = "inkhub,libra2-b-dark" }, {}
};
static struct i2c_driver driver = {
	.driver = { .name = "libra-dark", .of_match_table = ids, .suppress_bind_attrs = true },
	.probe = light_probe,
	.shutdown = light_shutdown,
};
static int __init light_init(void)
{
	return i2c_add_driver(&driver);
}
module_init(light_init);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("E70K10B zero-brightness diagnostic");
