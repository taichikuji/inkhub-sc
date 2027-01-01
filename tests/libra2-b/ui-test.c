// SPDX-License-Identifier: GPL-2.0
// VM-only adapter. No I2C, storage or real display, never bundled.
#include <linux/module.h>
#include <linux/delay.h>
#include <linux/input.h>
#include <linux/input/mt.h>
#define WIDTH 1680
#define HEIGHT 1264
#define PIXELS (WIDTH * HEIGHT)
#include "ui-fb.h"

static struct device *root;
static struct ui_fb test;
static struct input_dev *touch;

static struct input_dev *keys;

static bool fail_light;
module_param(fail_light, bool, 0600);

static ssize_t test_write(struct file *file, const char __user *data,
			  size_t count, loff_t *offset)
{
	u8 v[2];

	if (count != 2 || copy_from_user(v, data, 2) || v[0] > 100 || v[1] > 100)
		return -EINVAL;
	if (fail_light) {
		pr_info("LIGHT injected EIO\n");
		return -EIO;
	}
	pr_info("LIGHT request %u %u\n", v[0], v[1]);
	return count;
}

static const struct file_operations light_ops = {
	.owner = THIS_MODULE, .write = test_write,
};
static struct miscdevice light = {
	.name = "inkhub-light", .minor = MISC_DYNAMIC_MINOR,
	.mode = 0600, .fops = &light_ops,
};

static ssize_t page_store(struct device *d, struct device_attribute *a, const char *s, size_t n)
{
	int code = s[0] == 'u' ? KEY_F23 : KEY_F24;

	input_report_key(keys, code, 1);
	input_sync(keys);
	msleep(80);
	input_report_key(keys, code, 0);
	input_sync(keys);
	return n;
}
static DEVICE_ATTR_WO(page);

static int render(struct ui_fb *fb)
{
	int i, dark = 0, light = 0;

	for (i = 0; i < PIXELS; i++) {
		dark += fb->next[i] < 4;
		light += fb->next[i] > 12;
	}
	pr_info("UI FRAME dark=%d light=%d\n", dark, light);
	return 0;
}

static ssize_t tap_store(struct device *d, struct device_attribute *a, const char *s, size_t n)
{
	int x, y;
	if (sscanf(s, "%d %d", &x, &y) != 2)
		return -EINVAL;
	input_mt_slot(touch, 0);
	input_mt_report_slot_state(touch, MT_TOOL_FINGER, true);
	input_report_abs(touch, ABS_MT_POSITION_X, x);
	input_report_abs(touch, ABS_MT_POSITION_Y, y);
	input_mt_sync_frame(touch);
	input_sync(touch);
	msleep(80);
	input_mt_slot(touch, 0);
	input_mt_report_slot_state(touch, MT_TOOL_FINGER, false);
	input_mt_sync_frame(touch);
	input_sync(touch);
	return n;
}
static DEVICE_ATTR_WO(tap);

static int __init test_start(void)
{
	root = root_device_register("ui-test");
	if (IS_ERR(root))
		return PTR_ERR(root);
	touch = devm_input_allocate_device(root);
	if (!touch)
		return -ENOMEM;
	touch->name = "Synthetic Elan";
	input_set_abs_params(touch, ABS_MT_POSITION_X, 0, 1700, 0, 0);
	input_set_abs_params(touch, ABS_MT_POSITION_Y, 0, 1300, 0, 0);
	if (input_mt_init_slots(touch, 2, INPUT_MT_DIRECT) ||
	    input_register_device(touch) || device_create_file(root, &dev_attr_tap))
		return -EIO;
	keys = devm_input_allocate_device(root);
	if (!keys)
		return -ENOMEM;
	keys->name = "gpio-keys";
	input_set_capability(keys, EV_KEY, KEY_F23);
	input_set_capability(keys, EV_KEY, KEY_F24);
	if (input_register_device(keys) || device_create_file(root, &dev_attr_page) ||
	    misc_register(&light))
		return -EIO;
	return ui_register(root, &test, render);
}
module_init(test_start);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("InkHub launcher VM test only");
