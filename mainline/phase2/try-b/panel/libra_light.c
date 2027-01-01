// SPDX-License-Identifier: GPL-2.0
// RAM Try only. One owner, percentage requests, no raw register interface.
#include <linux/module.h>
#include <linux/of.h>
#include <linux/i2c.h>
#include <linux/regmap.h>
#include <linux/gpio/consumer.h>
#include <linux/delay.h>
#include <linux/firmware.h>
#include <linux/miscdevice.h>
#include <linux/fs.h>
#include <linux/uaccess.h>
#include "lm3630-b.h"

struct light {
	struct miscdevice node;
	struct mutex lock;
	struct delayed_work monitor;
	struct lamp hw;
	const struct point *table;
	unsigned long deadline;
	u8 percent, warmth;
	bool stopped, opened;
};

static void off(struct light *l)
{
	cut(&l->hw);
	l->percent = 0;
	l->stopped = true;
}

static void monitor(struct work_struct *work)
{
	struct light *l = container_of(to_delayed_work(work), struct light, monitor);

	mutex_lock(&l->lock);
	if (l->hw.on) {
		if (verify(&l->hw, "monitor-status", 9, 0) ||
		    verify(&l->hw, "monitor-control", 0, 6) ||
		    time_after_eq(jiffies, l->deadline))
			off(l);
		else
			schedule_delayed_work(&l->monitor, HZ);
	}
	mutex_unlock(&l->lock);
}

static void stop(struct light *l)
{
	mutex_lock(&l->lock);
	if (!l->stopped)
		off(l);
	mutex_unlock(&l->lock);
	cancel_delayed_work_sync(&l->monitor);
}

static struct light *owner(struct file *file)
{
	return container_of(file->private_data, struct light, node);
}

static int light_open(struct inode *inode, struct file *file)
{
	struct light *l = owner(file);
	int ret = 0;

	mutex_lock(&l->lock);
	if (l->opened || l->stopped)
		ret = -EBUSY;
	else
		l->opened = true;
	mutex_unlock(&l->lock);
	return ret;
}

static int light_close(struct inode *inode, struct file *file)
{
	stop(owner(file));
	return 0;
}

static ssize_t light_write(struct file *file, const char __user *data,
			   size_t count, loff_t *offset)
{
	struct light *l = owner(file);
	const struct point *p;
	u8 v[2];
	int ret;

	if (count != 2 || copy_from_user(v, data, 2) || v[0] > 100 || v[1] > 100)
		return -EINVAL;
	p = v[0] ? &l->table[v[1] * 100 + v[0] - 1] : NULL;
	mutex_lock(&l->lock);
	if (l->stopped) {
		ret = -ESHUTDOWN;
		goto out;
	}
	ret = illuminate(&l->hw, p);
	if (ret) {
		l->stopped = true;
		l->percent = 0;
		pr_err("libra-light: stopped after %s, error=%d\n", l->hw.stage, ret);
		goto out;
	}
	l->percent = v[0];
	l->warmth = v[1];
	if (p) {
		l->deadline = jiffies + 60 * HZ;
		schedule_delayed_work(&l->monitor, HZ);
	}
	pr_info("libra-light: %u%% warmth %u%% A=%u B=%u on=%d\n",
		v[0], v[1], p ? p->a : 0, p ? p->b : 0, l->hw.on);
out:
	mutex_unlock(&l->lock);
	return ret ? ret : 2;
}

static const struct file_operations ops = {
	.owner = THIS_MODULE, .open = light_open, .write = light_write,
	.release = light_close,
};

static ssize_t state_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct light *l = dev_get_drvdata(dev);
	int n;

	mutex_lock(&l->lock);
	n = sysfs_emit(buf, "light=%u warmth=%u hwen=%d power=%d stopped=%d fault=%d\n",
		       l->percent, l->warmth, gpiod_get_value_cansleep(l->hw.enable),
		       gpiod_get_value_cansleep(l->hw.power), l->stopped, l->hw.fault);
	if (l->hw.fault)
		n += sysfs_emit_at(buf, n, "bus=0 addr=0x36 stage=%s op=%s reg=%d expected=%d observed=%d\n",
				   l->hw.stage, l->hw.op, l->hw.reg, l->hw.expected, l->hw.observed);
	mutex_unlock(&l->lock);
	return n;
}

static ssize_t state_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	if (!sysfs_streq(buf, "stop"))
		return -EINVAL;
	stop(dev_get_drvdata(dev));
	return count;
}
static DEVICE_ATTR_RW(state);

static int light_probe(struct i2c_client *client)
{
	static const struct regmap_config cfg = {
		.reg_bits = 8, .val_bits = 8, .max_register = 0x50,
	};
	struct device *dev = &client->dev;
	const struct firmware *fw;
	struct light *l;
	int ret;

	if (!of_machine_is_compatible("kobo,libra2-b") ||
	    client->addr != 0x36 || client->adapter->nr != 0)
		return -ENODEV;
	l = devm_kzalloc(dev, sizeof(*l), GFP_KERNEL);
	if (!l)
		return -ENOMEM;
	ret = request_firmware_direct(&fw, "b-light", dev);
	if (ret)
		return ret;
	if (fw->size == 101 * 100 * sizeof(struct point))
		l->table = devm_kmemdup(dev, fw->data, fw->size, GFP_KERNEL);
	release_firmware(fw);
	if (!l->table)
		return -EINVAL;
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
	INIT_DELAYED_WORK(&l->monitor, monitor);
	i2c_set_clientdata(client, l);
	l->node = (struct miscdevice) {
		.name = "inkhub-light", .minor = MISC_DYNAMIC_MINOR,
		.fops = &ops, .mode = 0600,
	};
	ret = device_create_file(dev, &dev_attr_state);
	if (ret)
		return ret;
	ret = misc_register(&l->node);
	if (ret)
		device_remove_file(dev, &dev_attr_state);
	return ret;
}

static void light_shutdown(struct i2c_client *client)
{
	stop(i2c_get_clientdata(client));
}

static const struct of_device_id ids[] = {
	{ .compatible = "inkhub,libra2-b-light" }, {}
};
static struct i2c_driver driver = {
	.driver = { .name = "libra-light", .of_match_table = ids, .suppress_bind_attrs = true },
	.probe = light_probe,
	.shutdown = light_shutdown,
};
/* Built only into the sealed RAM session. No module unload path. */
static int __init light_init(void)
{
	return i2c_add_driver(&driver);
}
module_init(light_init);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("E70K10B calibrated RAM frontlight");
