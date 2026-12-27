#ifndef CAVE_SQLITE_MEMORY_H
#define CAVE_SQLITE_MEMORY_H
#include <stdint.h>
typedef struct cave_store cave_store;
typedef struct {
    int64_t store,loop,revision,fence,config,registry,clock,seq1,seq2;
    uint8_t digest[32];
} cave_checkpoint;
enum { CAVE_COMMITTED=0,CAVE_HISTORICAL=1,CAVE_STALE=2,CAVE_BUSY=3,CAVE_INVALID=4,CAVE_UNKNOWN=5,CAVE_ERROR=6 };
/* Memory-only fixture: no supplied path, no SQL or device operation. Handle is linear:
 * close consumes it; callers never use a freed handle. Not a durable store or Rattle FFI proof. */
int cave_memory_open(const cave_checkpoint *initial,cave_store **out);
int cave_memory_read(cave_store *h,cave_checkpoint *out);
int cave_memory_apply(cave_store *h,const uint8_t attempt[16],const cave_checkpoint *prior,const cave_checkpoint *next);
int cave_memory_close(cave_store *h);
#endif
