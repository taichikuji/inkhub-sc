// SPDX-License-Identifier: GPL-2.0
/* Included by common.c. Use the built-in hash implementation before crypto
 * registration. Signature verification is performed by the trusted host. */
#include <crypto/sha256_base.h>
#include "handoff.h"

static int __init b_digest(const u8 *buf, unsigned int size, const u8 *expected)
{
	struct {
		struct shash_desc desc;
		struct sha256_state state;
	} ctx = {};
	u8 sum[SHA256_DIGEST_SIZE];

	sha256_base_init(&ctx.desc);
	return crypto_sha256_finup(&ctx.desc, buf, size, sum) ||
		memcmp(sum, expected, sizeof(sum));
}

int __init libra_b_handoff(void)
{
	struct b_items items;
	const u8 *data, *hw, *fw;
	int size;

	BUILD_BUG_ON(sizeof(NTX_FW_LM3630FL_dualcolor_percent_tab) != 844);
	BUILD_BUG_ON(sizeof(NTX_FW_LM3630FL_dualcolor_hdr) != 16);
	if (!of_chosen)
		return -ENODEV;
	data = of_get_property(of_chosen, "inkhub,ntx-v1", &size);
	if (!data || size != 64 + 1024 + 131072)
		return -EINVAL;
	hw = data + 64;
	fw = hw + 1024;
	if (b_digest(hw, 1024, data) || b_digest(fw, 131072, data + 32) ||
	    b_windows(hw, 1024, fw, 131072, &items))
		return -EINVAL;
	/* Publish only the bounded structures needed by this board. Never run
	 * the generic vendor callbacks or map addresses from bootargs. */
	gptHWCFG = kmemdup(hw, sizeof(*gptHWCFG), GFP_KERNEL);
	gptLm3630fl_dualcolor_tab_hdr = kmemdup(items.header, 16, GFP_KERNEL);
	gptLm3630fl_dualcolor_percent_tab = kmemdup(items.rows, 11 * 844, GFP_KERNEL);
	if (!gptHWCFG || !gptLm3630fl_dualcolor_tab_hdr || !gptLm3630fl_dualcolor_percent_tab)
		return -ENOMEM;
	gIsCustomerUi = gptHWCFG->m_val.bUIStyle;
	return 0;
}
