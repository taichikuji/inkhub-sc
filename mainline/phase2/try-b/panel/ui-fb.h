// SPDX-License-Identifier: GPL-2.0
// RAM-only subset used by InkHub 1.0.1 inkhub-platform-linux/src/mxcfb.rs.
// No DMA mapping or control of clocks, calibration or waveforms from userspace.
#include <linux/fb.h>
#include <linux/miscdevice.h>
#include <linux/vmalloc.h>
#include <linux/workqueue.h>
#include <linux/mutex.h>

#define SEND_V1 0x4040462e
#define WAIT_V1 0x4004462f
#define FRAME_LIMIT 32

struct ui_fb {
	struct miscdevice node;
	struct delayed_work work;
	struct mutex lock;
	u8 *map, *pending, *next, *last;
	int (*present)(struct ui_fb *);
	unsigned int frames;
	bool stopped, busy;
	int fault;
};

static void ui_render(struct work_struct *work)
{
	struct ui_fb *fb = container_of(to_delayed_work(work), struct ui_fb, work);
	int ret;

	mutex_lock(&fb->lock);
	if (fb->stopped)
		goto out;
	memcpy(fb->next, fb->pending, PIXELS);
	if (fb->frames && !memcmp(fb->next, fb->last, PIXELS))
		goto out;
	fb->busy = true;
	mutex_unlock(&fb->lock);

	ret = fb->present(fb);
	mutex_lock(&fb->lock);
	if (ret) {
		fb->fault = ret;
		fb->stopped = true;
	} else {
		swap(fb->next, fb->last);
		if (++fb->frames >= FRAME_LIMIT)
			fb->stopped = true;
	}
	fb->busy = false;
	pr_info("libra-ui: frames=%u result=%d stopped=%d\n",
		fb->frames, ret, fb->stopped);
	mutex_unlock(&fb->lock);
	/* This same work item cannot run concurrently. Always rest with rails off. */
	msleep(1000);
	return;
out:
	mutex_unlock(&fb->lock);
}

static struct ui_fb *ui_file(struct file *file)
{
	return container_of(file->private_data, struct ui_fb, node);
}

static int ui_mmap(struct file *file, struct vm_area_struct *vma)
{
	if (vma->vm_pgoff || vma->vm_end - vma->vm_start != PAGE_ALIGN(PIXELS))
		return -EINVAL;
	return remap_vmalloc_range(vma, ui_file(file)->map, 0);
}

static long ui_ioctl(struct file *file, unsigned int cmd, unsigned long arg)
{
	struct ui_fb *fb = ui_file(file);
	void __user *ptr = (void __user *)arg;
	struct fb_var_screeninfo var = {
		.xres = WIDTH, .yres = HEIGHT, .xres_virtual = WIDTH,
		.yres_virtual = HEIGHT, .bits_per_pixel = 8, .grayscale = 1,
	};
	struct fb_fix_screeninfo fix = {
		.id = "InkHub RAM", .line_length = WIDTH, .smem_len = PIXELS,
		.visual = FB_VISUAL_STATIC_PSEUDOCOLOR,
	};
	u32 req[16];
	unsigned int i;
	int ret = 0;

	switch (cmd) {
	case FBIOGET_VSCREENINFO:
		return copy_to_user(ptr, &var, sizeof(var)) ? -EFAULT : 0;
	case FBIOGET_FSCREENINFO:
		return copy_to_user(ptr, &fix, sizeof(fix)) ? -EFAULT : 0;
	case WAIT_V1:
		flush_delayed_work(&fb->work);
		return READ_ONCE(fb->fault);
	case SEND_V1:
		if (copy_from_user(req, ptr, sizeof(req)))
			return -EFAULT;
		if (req[0] >= HEIGHT || req[1] >= WIDTH || !req[2] || !req[3] ||
		    req[2] > WIDTH - req[1] || req[3] > HEIGHT - req[0] ||
		    req[5] > 1 || req[8])
			return -EINVAL;
		mutex_lock(&fb->lock);
		if (fb->stopped) {
			ret = -ESHUTDOWN;
		} else if (fb->frames || req[2] != 1 || req[3] != 1) {
			/* Ignore the launcher's one-pixel takeover. Snapshot completed
			 * paints only, never scan a buffer still mapped by the UI. */
			for (i = 0; i < PIXELS; i++)
				fb->pending[i] = fb->map[i] >> 4;
			queue_delayed_work(system_long_wq, &fb->work, msecs_to_jiffies(120));
		}
		mutex_unlock(&fb->lock);
		return ret;
	default:
		return -ENOTTY;
	}
}

static const struct file_operations ui_ops = {
	.owner = THIS_MODULE, .mmap = ui_mmap, .unlocked_ioctl = ui_ioctl,
};

static void ui_stop(struct ui_fb *fb)
{
	mutex_lock(&fb->lock);
	fb->stopped = true;
	mutex_unlock(&fb->lock);
	cancel_delayed_work_sync(&fb->work);
}

static struct ui_fb *ui_node(struct device *dev)
{
	struct miscdevice *node = dev_get_drvdata(dev);

	return container_of(node, struct ui_fb, node);
}

static ssize_t state_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	struct ui_fb *fb = ui_node(dev);
	int n;

	mutex_lock(&fb->lock);
	n = sysfs_emit(buf, "frames=%u busy=%d stopped=%d fault=%d\n",
		       fb->frames, fb->busy, fb->stopped, fb->fault);
	mutex_unlock(&fb->lock);
	return n;
}

static ssize_t state_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	if (!sysfs_streq(buf, "stop"))
		return -EINVAL;
	ui_stop(ui_node(dev));
	return count;
}
static DEVICE_ATTR_RW(state);
static struct attribute *ui_attrs[] = { &dev_attr_state.attr, NULL };
ATTRIBUTE_GROUPS(ui);

static void ui_release(void *arg)
{
	struct ui_fb *fb = arg;

	ui_stop(fb);
	misc_deregister(&fb->node);
	vfree(fb->pending);
	vfree(fb->map);
}

static int ui_register(struct device *dev, struct ui_fb *fb,
		       int (*present)(struct ui_fb *))
{
	int ret;

	fb->node = (struct miscdevice) {
		.name = "fb0", .minor = MISC_DYNAMIC_MINOR, .mode = 0600,
		.fops = &ui_ops, .groups = ui_groups,
	};
	fb->map = vmalloc_user(PAGE_ALIGN(PIXELS));
	if (!fb->map)
		return -ENOMEM;
	fb->pending = vzalloc(3 * PIXELS);
	if (!fb->pending) {
		vfree(fb->map);
		return -ENOMEM;
	}
	fb->next = fb->pending + PIXELS;
	fb->last = fb->next + PIXELS;
	memset(fb->map, 255, PIXELS);
	fb->present = present;
	mutex_init(&fb->lock);
	INIT_DELAYED_WORK(&fb->work, ui_render);
	ret = misc_register(&fb->node);
	if (ret) {
		vfree(fb->pending);
		vfree(fb->map);
		return ret;
	}
	return devm_add_action_or_reset(dev, ui_release, fb);
}
