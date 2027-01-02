// SPDX-License-Identifier: GPL-2.0
// Supervised E70K10B radio cycles, with no power transition on probe.
// GPIO order from Kobo imx_ntx_io.c, _ntx_wifi_bt_power_ctrl (bWifi 14).
#include <linux/delay.h>
#include <linux/gpio/consumer.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/pinctrl/consumer.h>
#include <linux/platform_device.h>
#include <linux/reboot.h>
#include <linux/workqueue.h>

struct host {
	struct of_changeset changes;
	struct device_node *node;
};

struct radio {
	struct device *dev;
	struct gpio_desc *power, *wlan, *bt;
	struct pinctrl *pins;
	struct pinctrl_state *off;
	struct host sd, uart;
	struct mutex lock;
	struct delayed_work timeout;
	struct notifier_block reboot;
	enum { READY, WIFI, BOTH, STOPPED } state;
	int fault;
};

static int prepare(struct host *host, const char *alias, u32 expected)
{
	u32 addr;

	host->node = of_find_node_by_path(alias);
	if (!host->node || of_device_is_available(host->node) ||
	    of_property_read_u32(host->node, "reg", &addr) || addr != expected)
		return -EINVAL;
	of_changeset_init(&host->changes);
	return of_changeset_update_prop_string(&host->changes, host->node, "status", "okay");
}

static int drive(struct gpio_desc *line, int value)
{
	int err = gpiod_set_value_cansleep(line, value);

	if (err)
		return err;
	return gpiod_get_value_cansleep(line) == value ? 0 : -EIO;
}

static void record(struct radio *r, const char *stage, int err)
{
	if (err) {
		dev_err(r->dev, "%s: %d\n", stage, err);
		if (!r->fault)
			r->fault = err;
	}
}

static void disable_host(struct radio *r, struct host *host)
{
	if (of_device_is_available(host->node))
		record(r, host->node->name, of_changeset_revert(&host->changes));
}

static void stop(struct radio *r)
{
	if (r->state == STOPPED)
		return;
	cancel_delayed_work(&r->timeout);
	// Removing UART first closes H5 and releases its enable GPIO.
	disable_host(r, &r->uart);
	if (!r->bt) {
		r->bt = devm_gpiod_get(r->dev, "bt", GPIOD_OUT_LOW);
		if (IS_ERR(r->bt)) {
			record(r, "BT reclaim", PTR_ERR(r->bt));
			r->bt = NULL;
		}
	}
	if (r->bt)
		record(r, "BT off", drive(r->bt, 0));
	// Finish any SDIO traffic before taking the chip out of service.
	disable_host(r, &r->sd);
	record(r, "WiFi off", drive(r->wlan, 0));
	record(r, "idle pads", pinctrl_select_state(r->pins, r->off));
	record(r, "rail off", drive(r->power, 0));
	r->state = STOPPED;
}

static void expire(struct work_struct *work)
{
	struct radio *r = container_of(to_delayed_work(work), struct radio, timeout);

	mutex_lock(&r->lock);
	if (r->state == WIFI || r->state == BOTH) {
		record(r, "deadline", -ETIMEDOUT);
		stop(r);
	}
	mutex_unlock(&r->lock);
}

static int restarting(struct notifier_block *nb, unsigned long mode, void *cmd)
{
	struct radio *r = container_of(nb, struct radio, reboot);

	mutex_lock(&r->lock);
	stop(r);
	mutex_unlock(&r->lock);
	return NOTIFY_DONE;
}

static ssize_t cycle_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	struct radio *r = dev_get_drvdata(dev);
	int err = 0;

	mutex_lock(&r->lock);
	if (sysfs_streq(buf, "stop")) {
		stop(r);
	} else if ((r->state == WIFI || r->state == BOTH) && sysfs_streq(buf, "renew")) {
		/* Extend only a live cycle. A queued expiry still wins the race. */
		mod_delayed_work(system_wq, &r->timeout, 60 * HZ);
	} else if ((r->state == WIFI || r->state == BOTH) && sysfs_streq(buf, "idle")) {
		stop(r);
		if (!r->fault)
			r->state = READY;
	} else if (r->state == READY && sysfs_streq(buf, "wifi")) {
		record(r, "control pads", pinctrl_select_default_state(dev));
		if (r->fault)
			goto finish;
		r->state = WIFI;
		schedule_delayed_work(&r->timeout, 60 * HZ);
		record(r, "rail on", drive(r->power, 1));
		if (!r->fault)
			record(r, "WiFi on", drive(r->wlan, 1));
		if (!r->fault) {
			msleep(20);
			record(r, "USDHC3", of_changeset_apply(&r->sd.changes));
		}
	} else if (r->state == WIFI && sysfs_streq(buf, "bt")) {
		r->state = BOTH;
		if (gpiod_get_value_cansleep(r->power) != 1 ||
		    gpiod_get_value_cansleep(r->wlan) != 1 ||
		    gpiod_get_value_cansleep(r->bt) != 0) {
			record(r, "BT precondition", -EIO);
		} else {
			// Hand off the low line to h5_btrtl_open for reset and startup.
			devm_gpiod_put(dev, r->bt);
			r->bt = NULL;
			record(r, "UART2", of_changeset_apply(&r->uart.changes));
		}
	} else {
		err = -EPERM;
	}
finish:
	if (err || r->fault)
		stop(r);
	if (r->fault)
		err = r->fault;
	mutex_unlock(&r->lock);
	return err ? err : count;
}

static ssize_t cycle_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct radio *r = dev_get_drvdata(dev);
	ssize_t n;

	mutex_lock(&r->lock);
	n = sysfs_emit(buf, "stopped=%d power=%d wlan=%d bt=%d fault=%d\n",
		       r->state == STOPPED, gpiod_get_value_cansleep(r->power),
		       gpiod_get_value_cansleep(r->wlan),
		       r->bt ? gpiod_get_value_cansleep(r->bt) : -1, r->fault);
	mutex_unlock(&r->lock);
	return n;
}
static DEVICE_ATTR_RW(cycle);

static int air_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct radio *r;
	struct gpio_desc *input;
	int err;

	if (!of_machine_is_compatible("kobo,libra2-b"))
		return -ENODEV;
	r = devm_kzalloc(dev, sizeof(*r), GFP_KERNEL);
	if (!r)
		return -ENOMEM;
	r->dev = dev;
	mutex_init(&r->lock);
	INIT_DELAYED_WORK(&r->timeout, expire);
	r->pins = devm_pinctrl_get(dev);
	if (IS_ERR(r->pins))
		return PTR_ERR(r->pins);
	r->off = pinctrl_lookup_state(r->pins, "off");
	if (IS_ERR(r->off))
		return PTR_ERR(r->off);
	r->power = devm_gpiod_get(dev, "power", GPIOD_OUT_LOW);
	if (IS_ERR(r->power))
		return PTR_ERR(r->power);
	r->wlan = devm_gpiod_get(dev, "wlan", GPIOD_OUT_LOW);
	r->bt = devm_gpiod_get(dev, "bt", GPIOD_OUT_LOW);
	if (IS_ERR(r->wlan) || IS_ERR(r->bt) || drive(r->power, 0) ||
	    drive(r->wlan, 0) || drive(r->bt, 0))
		return -EIO;
	input = devm_gpiod_get(dev, "wlan-int", GPIOD_IN);
	if (IS_ERR(input))
		return PTR_ERR(input);
	input = devm_gpiod_get(dev, "bt-int", GPIOD_IN);
	if (IS_ERR(input))
		return PTR_ERR(input);
	err = prepare(&r->sd, "mmc1", 0x2198000);
	if (!err)
		err = prepare(&r->uart, "serial1", 0x2024000);
	if (err)
		return err;
	platform_set_drvdata(pdev, r);
	r->reboot.notifier_call = restarting;
	err = devm_register_reboot_notifier(dev, &r->reboot);
	if (err)
		return err;
	return device_create_file(dev, &dev_attr_cycle);
}

static const struct of_device_id air_ids[] = {
	{ .compatible = "inkhub,libra2-b-air" }, {}
};
static struct platform_driver air_driver = {
	.probe = air_probe,
	.driver = { .name = "libra-air", .of_match_table = air_ids,
		    .suppress_bind_attrs = true },
};
// Only a clean idle transition is reusable. Stop and faults are terminal.
static int __init air_init(void)
{
	return platform_driver_register(&air_driver);
}
module_init(air_init);
MODULE_DESCRIPTION("Kobo Libra 2 B supervised RAM radio power control");
MODULE_LICENSE("GPL");
