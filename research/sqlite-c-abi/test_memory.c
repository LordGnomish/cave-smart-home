#include "memory.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <limits.h>
static void state(cave_store *h,const cave_checkpoint *expected){
    cave_checkpoint got;assert(cave_memory_read(h,&got)==CAVE_COMMITTED);
    assert(got.store==expected->store&&got.loop==expected->loop&&got.revision==expected->revision&&got.fence==expected->fence&&got.config==expected->config&&got.registry==expected->registry&&got.clock==expected->clock&&got.seq1==expected->seq1&&got.seq2==expected->seq2&&memcmp(got.digest,expected->digest,32)==0);
}
int main(void){
    cave_checkpoint old={.store=7,.loop=1,.revision=1,.fence=1,.config=2,.registry=3,.clock=5,.seq1=80,.seq2=90,.digest={1}};
    cave_checkpoint n=old;n.revision=2;n.fence=2;n.seq1=81;n.seq2=91;n.digest[0]=2;
    cave_checkpoint third=n;third.revision=3;third.fence=3;third.seq1=82;third.seq2=92;third.digest[0]=3;
    uint8_t a[16]={1},b[16]={2},bad[16]={0};
    cave_store *h=NULL;
    assert(cave_memory_open(&old,&h)==CAVE_COMMITTED);state(h,&old);puts("PASS memory initial");
    assert(cave_memory_apply(h,bad,&old,&n)==CAVE_INVALID);state(h,&old);puts("PASS zero attempt");
    cave_checkpoint wrong=n;wrong.seq2=90;
    assert(cave_memory_apply(h,a,&old,&wrong)==CAVE_INVALID);state(h,&old);puts("PASS cursor replay");
    wrong=n;wrong.config++;
    assert(cave_memory_apply(h,a,&old,&wrong)==CAVE_INVALID);state(h,&old);puts("PASS generation change");
    wrong=old;wrong.digest[0]=9;
    assert(cave_memory_apply(h,a,&wrong,&n)==CAVE_STALE);state(h,&old);puts("PASS exact prior digest");
    assert(cave_memory_apply(h,a,&old,&n)==CAVE_COMMITTED);state(h,&n);puts("PASS complete CAS");
    assert(cave_memory_apply(h,a,&old,&n)==CAVE_HISTORICAL);state(h,&n);puts("PASS identical historical receipt");
    wrong=n;wrong.digest[0]=9;
    assert(cave_memory_apply(h,a,&old,&wrong)==CAVE_INVALID);state(h,&n);puts("PASS attempt collision");
    assert(cave_memory_apply(h,b,&old,&n)==CAVE_STALE);state(h,&n);puts("PASS stale new attempt");
    assert(cave_memory_apply(h,b,&n,&third)==CAVE_COMMITTED);state(h,&third);
    assert(cave_memory_apply(h,a,&old,&n)==CAVE_HISTORICAL);state(h,&third);puts("PASS historical not current");
    assert(cave_memory_close(h)==CAVE_COMMITTED);
    puts("10 C SQLite in-memory ABI fixture cases PASS; not durable, no Rattle link");
    return 0;
}
