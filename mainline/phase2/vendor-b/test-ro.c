// SPDX-License-Identifier: GPL-2.0
/* The vendor queue can receive requests with REQ_DONTPREP. Exercise the
 * actual fetch loop, including several denials followed by a valid read. */
#include <assert.h>
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
enum { READ = 0, WRITE = 1, REQ_TYPE_FS = 1, REQ_DISCARD = 2,
       REQ_SECURE = 4, REQ_FLUSH = 8, REQ_DONTPREP = 16 };
struct request { unsigned int cmd_type, cmd_flags; int error; };
struct queue { struct request *next; int left; };
#define rq_data_dir(r) ((r)->cmd_flags & WRITE)
static struct request *blk_fetch_request(struct queue *q)
{
	if (!q->left) return NULL;
	q->left--;
	return q->next++;
}
static void __blk_end_request_all(struct request *req, int error)
{
	assert(!req->error);
	req->error = error;
}
static struct request *next_read(struct queue *q)
{
	struct request *req;
#include "fetch.h"
	return req;
}
int main(void)
{
	struct request requests[] = {
		{1, WRITE, 0}, {1, REQ_DONTPREP | WRITE, 0}, {1, REQ_DISCARD, 0},
		{1, REQ_FLUSH, 0}, {1, REQ_SECURE, 0}, {0, 0, 0}, {1, READ, 0}, {1, WRITE, 0}
	};
	struct queue q = {requests, 8};
	assert(next_read(&q) == requests + 6);
	assert(!next_read(&q));
	for (int i = 0; i < 8; i++) assert(requests[i].error == (i == 6 ? 0 : -EROFS));
	puts("MMC queue rejected writes, discard, flush, secure and non-FS requests");
}
