/*
 * kernel-shim.h: what bd71828-gauge.h takes from the kernel headers, as
 * plain C99 for the host harness. Only the names the gauge unit uses.
 */
#ifndef KERNEL_SHIM_H
#define KERNEL_SHIM_H

#include <errno.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef uint64_t u64;
typedef int32_t s32;
typedef int64_t s64;

static inline s64 div_s64(s64 dividend, s32 divisor)
{
	return dividend / divisor;
}

static inline s64 div64_s64(s64 dividend, s64 divisor)
{
	return dividend / divisor;
}

#define clamp_t(type, val, lo, hi) ({					\
	type __val = (val), __lo = (lo), __hi = (hi);			\
	__val < __lo ? __lo : (__val > __hi ? __hi : __val); })

#define min_t(type, a, b) ({						\
	type __a = (a), __b = (b);					\
	__a < __b ? __a : __b; })

#define max_t(type, a, b) ({						\
	type __a = (a), __b = (b);					\
	__a > __b ? __a : __b; })

#endif
