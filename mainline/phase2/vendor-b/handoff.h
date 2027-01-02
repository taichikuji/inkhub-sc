// SPDX-License-Identifier: GPL-2.0
/* E70K10B only. Never cast unbounded or unaligned NTX items. */
struct b_items {
	const unsigned char *header, *rows;
};

static int b_windows(const unsigned char *hw, size_t hn,
		     const unsigned char *fw, size_t fn, struct b_items *out)
{
	static const unsigned char tag[] = {255,252,92,197,92,197,207,255,120,86,52,18};
	struct b_items data = {0};
	unsigned int count, i, j;
	size_t pos = 52;

	if (!hw || !fw || hn != 1024 || fn != 131072 ||
	    memcmp(hw, "HW CONFIG v3.", 13) || hw[13] < 48 || hw[13] > 57 || hw[14] ||
	    hw[15] < 46 || hw[15] > 94 ||
	    hw[16] != 101 || hw[43] != 10 || hw[57] || hw[58] != 1 ||
	    hw[60] != 1 || hw[61] != 2 || memcmp(fw, "{NTXFW-->", 10))
		return -EINVAL;
	count = get_unaligned_le16(fw + 46);
	for (i = 0; i < count; i++) {
		unsigned int type, size;

		if (fn - pos < 56 || memcmp(fw + pos, tag, sizeof(tag)))
			return -EINVAL;
		type = get_unaligned_le16(fw + pos + 12);
		size = get_unaligned_le32(fw + pos + 16);
		pos += 56;
		if (size > fn - pos)
			return -EINVAL;
		if (type == 6) {
			if (data.header || size != 16 || get_unaligned_le32(fw + pos) != 11)
				return -EINVAL;
			data.header = fw + pos;
		} else if (type == 7) {
			if (data.rows || size != 11 * 844)
				return -EINVAL;
			data.rows = fw + pos;
		}
		pos += size;
	}
	if (!data.header || !data.rows)
		return -EINVAL;
	for (i = 0; i < 11; i++) {
		const unsigned char *row = data.rows + i * 844;
		for (j = 0; j < 200; j++) {
			unsigned int bank = j / 100;
			unsigned int code = row[136 + bank * 200 + j % 100] ?:
				row[32 + bank] ?: data.header[4 + bank];
			if (!code || (code > 31 && code != 255))
				return -EINVAL;
		}
	}
	if (data.rows[135] != 246 || data.rows[335] ||
	    data.rows[8440+55] || data.rows[8440+255] != 149)
		return -EINVAL;
	*out = data;
	return 0;
}
