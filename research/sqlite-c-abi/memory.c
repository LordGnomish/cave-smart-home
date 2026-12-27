#include "memory.h"
#include <sqlite3.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#define STATE_BYTES 104
struct cave_store { sqlite3 *db; int poisoned; };
static int nonzero(const uint8_t *p,size_t n) {
    for(size_t i=0;i<n;i++) if(p[i]) return 1;
    return 0;
}
static int valid(const cave_checkpoint *s) {
    return s && s->store>0 && s->loop>0 && s->revision>0 && s->fence>0 &&
      s->config>0 && s->registry>0 && s->clock>0 && s->seq1>=0 && s->seq2>=0 && nonzero(s->digest,32);
}
static int transition(const cave_checkpoint *a,const cave_checkpoint *b) {
    return valid(a)&&valid(b)&&a->store==b->store&&a->loop==b->loop&&a->config==b->config&&a->registry==b->registry&&a->clock==b->clock&&
      a->revision<INT64_MAX&&a->fence<INT64_MAX&&b->revision==a->revision+1&&b->fence==a->fence+1&&
      b->seq1>a->seq1&&b->seq2>a->seq2&&memcmp(a->digest,b->digest,32)!=0;
}
static void encode(const cave_checkpoint *s,uint8_t out[STATE_BYTES]) {
    const int64_t fields[]={s->store,s->loop,s->revision,s->fence,s->config,s->registry,s->clock,s->seq1,s->seq2};
    for(size_t i=0;i<9;i++) for(size_t j=0;j<8;j++) out[i*8+j]=(uint8_t)((uint64_t)fields[i]>>(56-8*j));
    memcpy(out+72,s->digest,32);
}
static int decode(const uint8_t in[STATE_BYTES],cave_checkpoint *s) {
    int64_t a[9];
    for(size_t i=0;i<9;i++){
        uint64_t v=0;
        for(size_t j=0;j<8;j++) v=(v<<8)|in[i*8+j];
        if(v>INT64_MAX) return 0;
        a[i]=(int64_t)v;
    }
    *s=(cave_checkpoint){.store=a[0],.loop=a[1],.revision=a[2],.fence=a[3],.config=a[4],.registry=a[5],.clock=a[6],.seq1=a[7],.seq2=a[8]};
    memcpy(s->digest,in+72,32);
    return valid(s);
}
static int run(sqlite3 *db,const char *fixed) { return sqlite3_exec(db,fixed,NULL,NULL,NULL); }
static int finish(sqlite3_stmt *st,int rc) { int h=sqlite3_finalize(st);return rc==SQLITE_OK?h:rc; }
static int step_one(sqlite3 *db,sqlite3_stmt *st) {
    int rc=sqlite3_step(st);
    if(rc==SQLITE_DONE) rc=sqlite3_changes(db)==1?SQLITE_OK:SQLITE_CONSTRAINT;
    return finish(st,rc);
}
static int put_head(sqlite3 *db,const uint8_t *s) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(db,"INSERT INTO head VALUES(1,?1)",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    rc=sqlite3_bind_blob(st,1,s,STATE_BYTES,SQLITE_TRANSIENT);
    return rc==SQLITE_OK?step_one(db,st):finish(st,rc);
}
static int insert_cursor(sqlite3 *db,int id,int64_t seq) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(db,"INSERT INTO cursors VALUES(?1,?2)",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    if((rc=sqlite3_bind_int(st,1,id))==SQLITE_OK) rc=sqlite3_bind_int64(st,2,seq);
    return rc==SQLITE_OK?step_one(db,st):finish(st,rc);
}
int cave_memory_open(const cave_checkpoint *initial,cave_store **out) {
    if(!out) return CAVE_INVALID;
    *out=NULL;
    if(!valid(initial)) return CAVE_INVALID;
    cave_store *h=calloc(1,sizeof *h);
    if(!h)return CAVE_ERROR;
    int rc=sqlite3_open_v2(":memory:",&h->db,SQLITE_OPEN_READWRITE|SQLITE_OPEN_CREATE,NULL);
    uint8_t state[STATE_BYTES];encode(initial,state);
    if(rc==SQLITE_OK) rc=run(h->db,"PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; BEGIN IMMEDIATE; CREATE TABLE head(id INTEGER PRIMARY KEY CHECK(id=1),state BLOB NOT NULL); CREATE TABLE cursors(ch INTEGER PRIMARY KEY,seq INTEGER NOT NULL); CREATE TABLE receipts(attempt BLOB PRIMARY KEY,prior BLOB NOT NULL,next BLOB NOT NULL);");
    if(rc==SQLITE_OK)rc=put_head(h->db,state);
    if(rc==SQLITE_OK)rc=insert_cursor(h->db,1,initial->seq1);
    if(rc==SQLITE_OK)rc=insert_cursor(h->db,2,initial->seq2);
    if(rc==SQLITE_OK)rc=run(h->db,"COMMIT");
    if(rc!=SQLITE_OK){if(h->db)sqlite3_close(h->db);free(h);return CAVE_ERROR;}
    *out=h;return CAVE_COMMITTED;
}
static int fetch_state(cave_store *h,cave_checkpoint *out) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(h->db,"SELECT state FROM head WHERE id=1",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    rc=sqlite3_step(st);
    if(rc!=SQLITE_ROW||sqlite3_column_bytes(st,0)!=STATE_BYTES||!sqlite3_column_blob(st,0)||!decode(sqlite3_column_blob(st,0),out)){
        sqlite3_finalize(st);return SQLITE_CORRUPT;
    }
    rc=sqlite3_step(st);rc=finish(st,rc==SQLITE_DONE?SQLITE_OK:SQLITE_CORRUPT);
    if(rc!=SQLITE_OK)return rc;
    rc=sqlite3_prepare_v2(h->db,"SELECT ch,seq FROM cursors ORDER BY ch",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    for(int id=1;id<=2;id++){
        if(sqlite3_step(st)!=SQLITE_ROW||sqlite3_column_int(st,0)!=id||sqlite3_column_int64(st,1)!=(id==1?out->seq1:out->seq2))return finish(st,SQLITE_CORRUPT);
    }
    return finish(st,sqlite3_step(st)==SQLITE_DONE?SQLITE_OK:SQLITE_CORRUPT);
}
int cave_memory_read(cave_store *h,cave_checkpoint *out) {
    if(!h||!out||h->poisoned)return CAVE_INVALID;
    memset(out,0,sizeof *out);
    if(fetch_state(h,out)!=SQLITE_OK){memset(out,0,sizeof *out);return CAVE_ERROR;}
    return CAVE_COMMITTED;
}
static int receipt_lookup(sqlite3 *db,const uint8_t *attempt,const uint8_t *prior,const uint8_t *next,int *found) {
    sqlite3_stmt *st=NULL;*found=0;
    int rc=sqlite3_prepare_v2(db,"SELECT prior,next FROM receipts WHERE attempt=?1",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    if((rc=sqlite3_bind_blob(st,1,attempt,16,SQLITE_TRANSIENT))!=SQLITE_OK)return finish(st,rc);
    rc=sqlite3_step(st);
    if(rc==SQLITE_DONE)return finish(st,SQLITE_OK);
    if(rc!=SQLITE_ROW)return finish(st,rc);
    *found=1;
    if(sqlite3_column_bytes(st,0)!=STATE_BYTES||sqlite3_column_bytes(st,1)!=STATE_BYTES||
       !sqlite3_column_blob(st,0)||!sqlite3_column_blob(st,1)||
       memcmp(sqlite3_column_blob(st,0),prior,STATE_BYTES)||memcmp(sqlite3_column_blob(st,1),next,STATE_BYTES))
        return finish(st,SQLITE_CONSTRAINT);
    return finish(st,sqlite3_step(st)==SQLITE_DONE?SQLITE_OK:SQLITE_CORRUPT);
}
static int update_head(sqlite3 *db,const uint8_t *prior,const uint8_t *next) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(db,"UPDATE head SET state=?1 WHERE id=1 AND state=?2",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    if((rc=sqlite3_bind_blob(st,1,next,STATE_BYTES,SQLITE_TRANSIENT))==SQLITE_OK)rc=sqlite3_bind_blob(st,2,prior,STATE_BYTES,SQLITE_TRANSIENT);
    return rc==SQLITE_OK?step_one(db,st):finish(st,rc);
}
static int update_cursor(sqlite3 *db,int id,int64_t old,int64_t next) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(db,"UPDATE cursors SET seq=?1 WHERE ch=?2 AND seq=?3",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    if((rc=sqlite3_bind_int64(st,1,next))==SQLITE_OK&&(rc=sqlite3_bind_int(st,2,id))==SQLITE_OK)rc=sqlite3_bind_int64(st,3,old);
    return rc==SQLITE_OK?step_one(db,st):finish(st,rc);
}
static int append_receipt(sqlite3 *db,const uint8_t *attempt,const uint8_t *prior,const uint8_t *next) {
    sqlite3_stmt *st=NULL;int rc=sqlite3_prepare_v2(db,"INSERT INTO receipts VALUES(?1,?2,?3)",-1,&st,NULL);
    if(rc!=SQLITE_OK)return rc;
    if((rc=sqlite3_bind_blob(st,1,attempt,16,SQLITE_TRANSIENT))==SQLITE_OK&&
       (rc=sqlite3_bind_blob(st,2,prior,STATE_BYTES,SQLITE_TRANSIENT))==SQLITE_OK)rc=sqlite3_bind_blob(st,3,next,STATE_BYTES,SQLITE_TRANSIENT);
    return rc==SQLITE_OK?step_one(db,st):finish(st,rc);
}
static int rollback(cave_store *h,int outcome) {
    if(run(h->db,"ROLLBACK")!=SQLITE_OK){h->poisoned=1;return CAVE_UNKNOWN;}
    return outcome;
}
int cave_memory_apply(cave_store *h,const uint8_t attempt[16],const cave_checkpoint *prior,const cave_checkpoint *next) {
    if(!h||h->poisoned||!attempt||!nonzero(attempt,16)||!transition(prior,next))return CAVE_INVALID;
    uint8_t a[STATE_BYTES],b[STATE_BYTES],cur[STATE_BYTES];encode(prior,a);encode(next,b);
    int rc=run(h->db,"BEGIN IMMEDIATE");
    if(rc!=SQLITE_OK)return rc==SQLITE_BUSY||rc==SQLITE_LOCKED?CAVE_BUSY:CAVE_ERROR;
    cave_checkpoint actual;
    if(fetch_state(h,&actual)!=SQLITE_OK)return rollback(h,CAVE_ERROR);
    int found=0;
    rc=receipt_lookup(h->db,attempt,a,b,&found);
    if(rc!=SQLITE_OK)return rollback(h,rc==SQLITE_CONSTRAINT?CAVE_INVALID:CAVE_ERROR);
    if(found)return rollback(h,CAVE_HISTORICAL);
    encode(&actual,cur);
    if(memcmp(cur,a,STATE_BYTES))return rollback(h,CAVE_STALE);
    if(update_head(h->db,a,b)!=SQLITE_OK||update_cursor(h->db,1,prior->seq1,next->seq1)!=SQLITE_OK||
       update_cursor(h->db,2,prior->seq2,next->seq2)!=SQLITE_OK||append_receipt(h->db,attempt,a,b)!=SQLITE_OK)
        return rollback(h,CAVE_ERROR);
    if(run(h->db,"COMMIT")!=SQLITE_OK){h->poisoned=1;return CAVE_UNKNOWN;}
    return CAVE_COMMITTED;
}
int cave_memory_close(cave_store *h) {
    if(!h)return CAVE_INVALID;
    int rc=sqlite3_close(h->db); /* no retained statements by interface contract */
    if(rc!=SQLITE_OK)return CAVE_ERROR; /* caller still owns handle */
    free(h);return CAVE_COMMITTED;
}
