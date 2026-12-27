
#define _POSIX_C_SOURCE 200809L
#include <sqlite3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <limits.h>
/* Synthetic isolated receipt consumption, never real device I/O. */
/* Typed subset of the existing native Hue verdict, power on/off only.
 * Values are fixture evidence, NOT an authenticated native verdict or FFI. */
typedef struct {
    sqlite3_int64 receipt_id,pair_epoch,policy_generation,policy_until;
    sqlite3_int64 controller,physical,binding,registry,profile,profile_revision;
    sqlite3_int64 intent_seq,observation_expiry,op,value;
    int verified;
} HueFixture;
typedef struct {
    sqlite3_int64 scope,rev,cfg,snap,sf,lease,lf,obs,now,expires;
    const char *attempt,*emission,*oldhash,*newhash,*cfghash,*receipt;
    const HueFixture *hue;
} Args;
#define A64 "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
#define B64 "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
#define C64 "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
#define D64 "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
#define E64 "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"
static Args base(void){return (Args){.scope=1,.rev=30,.cfg=2,.snap=11,.sf=21,.lease=5,.lf=7,.obs=101,.now=1001,.expires=1040,.attempt="attempt-a",.emission=E64,.oldhash=A64,.newhash=B64,.cfghash=C64,.receipt=D64};}
static int exec_sql(sqlite3 *db,const char *q){return sqlite3_exec(db,q,NULL,NULL,NULL)==SQLITE_OK;}
static int setup(sqlite3 *db) {
    return exec_sql(db,"CREATE TABLE authority(scope INTEGER PRIMARY KEY, rev INTEGER NOT NULL, digest TEXT NOT NULL, cfg INTEGER NOT NULL, cfg_hash TEXT NOT NULL, receipt TEXT NOT NULL, snap INTEGER NOT NULL, sf INTEGER NOT NULL, lease INTEGER NOT NULL, lf INTEGER NOT NULL, obs INTEGER NOT NULL, consumed_snap INTEGER NOT NULL, consumed_sf INTEGER NOT NULL, consumed_obs INTEGER NOT NULL, valid_until INTEGER NOT NULL, safe INTEGER NOT NULL, cutover INTEGER NOT NULL, known INTEGER NOT NULL);"
    "INSERT INTO authority VALUES(1,30,'" A64 "',2,'" C64 "','" D64 "',11,21,5,7,101,10,20,100,1050,1,0,1);"
    "CREATE TABLE consumption(attempt TEXT PRIMARY KEY, scope INTEGER NOT NULL REFERENCES authority(scope), emission TEXT NOT NULL, old_rev INTEGER NOT NULL, old_hash TEXT NOT NULL, next_rev INTEGER NOT NULL, next_hash TEXT NOT NULL, cfg INTEGER NOT NULL, cfg_hash TEXT NOT NULL, receipt TEXT NOT NULL, snap INTEGER NOT NULL, sf INTEGER NOT NULL, lease INTEGER NOT NULL, lf INTEGER NOT NULL, obs INTEGER NOT NULL, expires INTEGER NOT NULL, UNIQUE(scope,emission), UNIQUE(scope,cfg,snap), UNIQUE(scope,cfg,sf), UNIQUE(scope,cfg,obs));"
    "CREATE TABLE hue_authority(scope INTEGER PRIMARY KEY, receipt_id INTEGER NOT NULL, epoch INTEGER NOT NULL, policy INTEGER NOT NULL, policy_until INTEGER NOT NULL, controller INTEGER NOT NULL, physical INTEGER NOT NULL, binding INTEGER NOT NULL, registry INTEGER NOT NULL, profile INTEGER NOT NULL, profile_revision INTEGER NOT NULL, intent_seq INTEGER NOT NULL, observation_expiry INTEGER NOT NULL, op INTEGER NOT NULL, value INTEGER NOT NULL);"
    "CREATE TABLE hue_intent(attempt TEXT PRIMARY KEY REFERENCES consumption(attempt), scope INTEGER NOT NULL, receipt_id INTEGER NOT NULL, epoch INTEGER NOT NULL, policy INTEGER NOT NULL, policy_until INTEGER NOT NULL, controller INTEGER NOT NULL, physical INTEGER NOT NULL, binding INTEGER NOT NULL, registry INTEGER NOT NULL, profile INTEGER NOT NULL, profile_revision INTEGER NOT NULL, intent_seq INTEGER NOT NULL, observation_expiry INTEGER NOT NULL, op INTEGER NOT NULL, value INTEGER NOT NULL, admitted_at INTEGER NOT NULL, status INTEGER NOT NULL CHECK(status IN(0,2,3)));"
    "INSERT INTO hue_authority VALUES(1,77,7,42,1050,11,22,3,3,4,8,11,1030,2,1);");
}
static int bind_int(sqlite3_stmt *st,const char *key,sqlite3_int64 n){int i=sqlite3_bind_parameter_index(st,key);return !i||sqlite3_bind_int64(st,i,n)==SQLITE_OK;}
static int bind_text(sqlite3_stmt *st,const char *key,const char *v){int i=sqlite3_bind_parameter_index(st,key);return !i||sqlite3_bind_text(st,i,v,-1,SQLITE_TRANSIENT)==SQLITE_OK;}
static int bind_hue(sqlite3_stmt *st,const HueFixture *h) {
    return !h||(bind_int(st,":rid",h->receipt_id)&&bind_int(st,":epoch",h->pair_epoch)&&bind_int(st,":policy",h->policy_generation)&&bind_int(st,":policy_until",h->policy_until)&&bind_int(st,":controller",h->controller)&&bind_int(st,":physical",h->physical)&&bind_int(st,":binding",h->binding)&&bind_int(st,":registry",h->registry)&&bind_int(st,":profile",h->profile)&&bind_int(st,":profile_revision",h->profile_revision)&&bind_int(st,":intent_seq",h->intent_seq)&&bind_int(st,":observation_expiry",h->observation_expiry)&&bind_int(st,":op",h->op)&&bind_int(st,":value",h->value));
}
#define HUE_EXACT "scope=:scope AND receipt_id=:rid AND epoch=:epoch AND policy=:policy AND policy_until=:policy_until AND controller=:controller AND physical=:physical AND binding=:binding AND registry=:registry AND profile=:profile AND profile_revision=:profile_revision AND intent_seq=:intent_seq AND observation_expiry=:observation_expiry AND op=:op AND value=:value"
static int bind_all(sqlite3_stmt *st,Args x) {
    return bind_hue(st,x.hue)&&bind_int(st,":scope",x.scope)&&bind_int(st,":rev",x.rev)&&bind_int(st,":nextrev",x.rev+1)&&bind_int(st,":cfg",x.cfg)&&bind_int(st,":snap",x.snap)&&bind_int(st,":sf",x.sf)&&bind_int(st,":lease",x.lease)&&bind_int(st,":lf",x.lf)&&bind_int(st,":obs",x.obs)&&bind_int(st,":now",x.now)&&bind_int(st,":expires",x.expires)&&bind_text(st,":attempt",x.attempt)&&bind_text(st,":emission",x.emission)&&bind_text(st,":oldhash",x.oldhash)&&bind_text(st,":newhash",x.newhash)&&bind_text(st,":cfghash",x.cfghash)&&bind_text(st,":receipt",x.receipt);
}
static int count(sqlite3 *db,const char *q,const Args *x,sqlite3_int64 *out) {
    sqlite3_stmt *st=NULL; int ok=0;
    if(sqlite3_prepare_v2(db,q,-1,&st,NULL)==SQLITE_OK && (!x||bind_all(st,*x)) && sqlite3_step(st)==SQLITE_ROW && sqlite3_column_type(st,0)==SQLITE_INTEGER) {
        *out=sqlite3_column_int64(st,0);ok=sqlite3_step(st)==SQLITE_DONE;
    }
    if(sqlite3_finalize(st)!=SQLITE_OK) ok=0;
    return ok;
}
static int mutate(sqlite3 *db,const char *q,Args x,int *changes) {
    sqlite3_stmt *st=NULL;int ok=0;
    if(sqlite3_prepare_v2(db,q,-1,&st,NULL)==SQLITE_OK && bind_all(st,x) && sqlite3_step(st)==SQLITE_DONE){*changes=sqlite3_changes(db);ok=1;}
    if(sqlite3_finalize(st)!=SQLITE_OK)ok=0;
    return ok;
}
static int hash_ok(const char *s){if(!s||strlen(s)!=64)return 0;for(size_t i=0;i<64;i++){if(!((s[i]>='0'&&s[i]<='9')||(s[i]>='a'&&s[i]<='f')))return 0;}return 1;}
/* 1 = new committed local receipt; 2 historical read, never re-consume;
 * 3 conflict/invalid; 4 stale/expired; -1 error/unknown, reconcile receipt.
 * fault is used only by this isolated experiment. */
static int consume(sqlite3 *db,Args x,int fault) {
    const HueFixture *h=x.hue;
    if(h&&(h->verified!=1||h->receipt_id<=0||h->pair_epoch<=0||h->policy_generation<=0||h->policy_until<x.expires||h->controller<=0||h->physical<=0||h->binding<=0||h->registry<=0||h->profile<=0||h->profile_revision<=0||h->intent_seq<=0||h->observation_expiry<x.expires||!((h->op==1&&h->value==0)||(h->op==2&&h->value==1))))return 3;
    if(x.scope<=0||x.rev<=0||x.rev==INT64_MAX||x.cfg<=0||x.snap<=0||x.sf<=0||x.lease<=0||x.lf<=0||x.obs<=0||x.now<0||x.expires<=0||!x.attempt||strlen(x.attempt)==0||strlen(x.attempt)>64||!hash_ok(x.emission)||!hash_ok(x.oldhash)||!hash_ok(x.newhash)||!hash_ok(x.cfghash)||!hash_ok(x.receipt)||!strcmp(x.oldhash,x.newhash))return 3;
    if(!exec_sql(db,"BEGIN IMMEDIATE"))return -1;
    sqlite3_int64 found=0;int result=-1,changed=0;
    if(!count(db,"SELECT COUNT(*) FROM consumption WHERE attempt=:attempt",&x,&found))goto rollback;
    if(found!=0) {
        if(!count(db,"SELECT COUNT(*) FROM consumption WHERE attempt=:attempt AND scope=:scope AND emission=:emission AND old_rev=:rev AND old_hash=:oldhash AND next_rev=:nextrev AND next_hash=:newhash AND cfg=:cfg AND cfg_hash=:cfghash AND receipt=:receipt AND snap=:snap AND sf=:sf AND lease=:lease AND lf=:lf AND obs=:obs AND expires=:expires",&x,&found))goto rollback;
        if(found==1){
            if(!count(db,x.hue?"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt AND " HUE_EXACT:"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt",&x,&found))goto rollback;
            result=(x.hue?found==1:found==0)?2:3;
        }else result=3;
        goto commit;
    }
    if(!count(db,"SELECT COUNT(*) FROM consumption WHERE scope=:scope AND (emission=:emission OR (cfg=:cfg AND (snap=:snap OR sf=:sf OR obs=:obs)))",&x,&found))goto rollback;
    if(found!=0){result=3;goto commit;}
    /* A new attempt or even a non-Hue consumption cannot bypass an unresolved
     * Hue intent for this scope. Recovery reads historical evidence only. */
    if(!count(db,"SELECT COUNT(*) FROM hue_intent WHERE scope=:scope AND status IN(0,2)",&x,&found))goto rollback;
    if(found!=0){result=4;goto commit;}
    if(x.now>=x.expires){result=4;goto commit;}
    if(x.hue){
        if(!count(db,"SELECT COUNT(*) FROM hue_authority WHERE " HUE_EXACT " AND policy_until>:now AND observation_expiry>:now",&x,&found))goto rollback;
        if(found!=1){result=4;goto commit;}
    }
    if(!mutate(db,"UPDATE authority SET rev=:nextrev,digest=:newhash,consumed_snap=:snap,consumed_sf=:sf,consumed_obs=:obs WHERE scope=:scope AND rev=:rev AND digest=:oldhash AND cfg=:cfg AND cfg_hash=:cfghash AND receipt=:receipt AND snap=:snap AND sf=:sf AND lease=:lease AND lf=:lf AND obs=:obs AND consumed_snap<:snap AND consumed_sf<:sf AND consumed_obs<:obs AND valid_until>:now AND valid_until>=:expires AND safe=1 AND cutover=0 AND known=1",x,&changed))goto rollback;
    if(changed==0){result=4;goto commit;}
    if(changed!=1)goto rollback;
    if(fault==1)goto rollback;
    if(fault==2)_exit(77);
    if(!mutate(db,"INSERT INTO consumption VALUES(:attempt,:scope,:emission,:rev,:oldhash,:nextrev,:newhash,:cfg,:cfghash,:receipt,:snap,:sf,:lease,:lf,:obs,:expires)",x,&changed)||changed!=1)goto rollback;
    if(x.hue&&(!mutate(db,"INSERT INTO hue_intent SELECT :attempt,scope,receipt_id,epoch,policy,policy_until,controller,physical,binding,registry,profile,profile_revision,intent_seq,observation_expiry,op,value,:now,0 FROM hue_authority WHERE " HUE_EXACT,x,&changed)||changed!=1))goto rollback;
    result=1;
commit:
    if(!exec_sql(db,"COMMIT"))goto rollback;
    if(fault==3)_exit(78);
    return result;
rollback:
    (void)exec_sql(db,"ROLLBACK");return -1;
}
static int verify(sqlite3 *db,int isnew){
    sqlite3_int64 n=0,m=0;
    const char *q=isnew?"SELECT COUNT(*) FROM authority WHERE scope=1 AND rev=31 AND digest='" B64 "' AND consumed_snap=11 AND consumed_sf=21 AND consumed_obs=101":"SELECT COUNT(*) FROM authority WHERE scope=1 AND rev=30 AND digest='" A64 "' AND consumed_snap=10 AND consumed_sf=20 AND consumed_obs=100";
    return count(db,q,NULL,&n)&&n==1&&count(db,"SELECT COUNT(*) FROM consumption",NULL,&m)&&m==isnew&&(!isnew||(count(db,"SELECT COUNT(*) FROM consumption WHERE attempt='attempt-a' AND old_rev=30 AND next_rev=31 AND snap=11 AND sf=21 AND lease=5 AND lf=7 AND obs=101 AND expires=1040",NULL,&n)&&n==1));
}
static sqlite3 *open_db(const char *path,int file){
    sqlite3 *db=NULL;sqlite3_int64 n=0;
    if(sqlite3_open_v2(path,&db,SQLITE_OPEN_READWRITE|SQLITE_OPEN_CREATE,NULL)!=SQLITE_OK)goto fail;
    if(!exec_sql(db,"PRAGMA foreign_keys=ON;PRAGMA synchronous=FULL;")||!count(db,"PRAGMA synchronous",NULL,&n)||n!=2||!count(db,"PRAGMA foreign_keys",NULL,&n)||n!=1)goto fail;
    if(file){sqlite3_stmt *st=NULL;int ok=0;if(sqlite3_prepare_v2(db,"PRAGMA journal_mode=WAL",-1,&st,NULL)==SQLITE_OK && sqlite3_step(st)==SQLITE_ROW){const unsigned char *v=sqlite3_column_text(st,0);ok=v&&strcmp((const char*)v,"wal")==0;}sqlite3_finalize(st);if(!ok)goto fail;}
    sqlite3_busy_timeout(db,50);
    return db;
fail: if(db)sqlite3_close(db);return NULL;
}
#define CHECK(name,expr) do{if(!(expr)){fprintf(stderr,"FAIL %s\n",name);return 1;}puts("PASS " name);++passed;}while(0)

#include "hue_dispatch_fixture.inc"
int main(void){
    unsigned passed=0; sqlite3 *db=open_db(":memory:",0);
    if(!db||!setup(db))return 1;
    Args x=base();x.rev=29;CHECK("stale_revision",consume(db,x,0)==4&&verify(db,0));
    x=base();x.oldhash=C64;CHECK("stale_authority_digest",consume(db,x,0)==4&&verify(db,0));
    x=base();x.cfg=3;CHECK("stale_config",consume(db,x,0)==4&&verify(db,0));
    x=base();x.receipt=A64;CHECK("stale_receipt",consume(db,x,0)==4&&verify(db,0));
    x=base();x.lease=6;CHECK("stale_lease",consume(db,x,0)==4&&verify(db,0));
    x=base();x.lf=8;CHECK("stale_lease_fence",consume(db,x,0)==4&&verify(db,0));
    x=base();x.snap=12;CHECK("stale_snapshot",consume(db,x,0)==4&&verify(db,0));
    x=base();x.sf=22;CHECK("stale_snapshot_fence",consume(db,x,0)==4&&verify(db,0));
    x=base();x.obs=102;CHECK("stale_observation",consume(db,x,0)==4&&verify(db,0));
    x=base();x.scope=2;CHECK("wrong_scope",consume(db,x,0)==4&&verify(db,0));
    x=base();x.now=x.expires;CHECK("expired",consume(db,x,0)==4&&verify(db,0));
    x=base();x.expires=1051;CHECK("authority_shorter",consume(db,x,0)==4&&verify(db,0));
    x=base();x.rev=INT64_MAX;CHECK("overflow",consume(db,x,0)==3&&verify(db,0));
    x=base();CHECK("safety_hold",exec_sql(db,"UPDATE authority SET safe=0")&&consume(db,x,0)==4&&exec_sql(db,"UPDATE authority SET safe=1")&&verify(db,0));
    CHECK("cutover",exec_sql(db,"UPDATE authority SET cutover=1")&&consume(db,x,0)==4&&exec_sql(db,"UPDATE authority SET cutover=0")&&verify(db,0));
    CHECK("unknown_commit",exec_sql(db,"UPDATE authority SET known=0")&&consume(db,x,0)==4&&exec_sql(db,"UPDATE authority SET known=1")&&verify(db,0));
    CHECK("rollback_between_head_and_receipt",consume(db,x,1)==-1&&verify(db,0));
    CHECK("new_atomic_receipt",consume(db,x,0)==1&&verify(db,1));
    x.now=2000;CHECK("exact_historical_read_after_expiry",consume(db,x,0)==2&&verify(db,1));
    x=base();x.emission=C64;CHECK("conflicting_attempt",consume(db,x,0)==3&&verify(db,1));
    x=base();x.attempt="attempt-b";CHECK("duplicate_emission",consume(db,x,0)==3&&verify(db,1));
    if(sqlite3_close(db)!=SQLITE_OK)return 1;
    umask(077);char dir[]="/tmp/cave-consume-XXXXXX";if(!mkdtemp(dir))return 1;
    char path[PATH_MAX];if(snprintf(path,sizeof path,"%s/app.db",dir)<0)return 1;
    db=open_db(path,1);if(!db||!setup(db)||sqlite3_close(db)!=SQLITE_OK)return 1;
    pid_t pid=fork();if(pid==0){sqlite3 *c=open_db(path,1);if(!c)_exit(91);(void)consume(c,base(),2);_exit(92);}if(pid<0)return 1;
    int status=0;if(waitpid(pid,&status,0)!=pid||!WIFEXITED(status)||WEXITSTATUS(status)!=77)return 1;
    db=open_db(path,1);CHECK("process_death_before_receipt_rollback",db&&verify(db,0));
    sqlite3 *other=open_db(path,1);CHECK("concurrent_busy_no_mutation",other&&exec_sql(db,"BEGIN IMMEDIATE")&&consume(other,base(),0)==-1&&exec_sql(db,"ROLLBACK")&&verify(db,0));
    if(sqlite3_close(other)!=SQLITE_OK||sqlite3_close(db)!=SQLITE_OK)return 1;
    pid=fork();if(pid==0){sqlite3 *c=open_db(path,1);if(!c)_exit(91);(void)consume(c,base(),3);_exit(92);}if(pid<0)return 1;
    if(waitpid(pid,&status,0)!=pid||!WIFEXITED(status)||WEXITSTATUS(status)!=78)return 1;
    db=open_db(path,1);CHECK("post_commit_process_death_exact_history",db&&verify(db,1)&&consume(db,base(),0)==2&&verify(db,1));
    CHECK("file_close_reopen",sqlite3_close(db)==SQLITE_OK&&(db=open_db(path,1))&&verify(db,1));
    if(sqlite3_close(db)!=SQLITE_OK)return 1;
    (void)unlink(path);char side[PATH_MAX];snprintf(side,sizeof side,"%s/app.db-wal",dir);(void)unlink(side);snprintf(side,sizeof side,"%s/app.db-shm",dir);(void)unlink(side);if(rmdir(dir)!=0)return 1;
    printf("%u named tests passed; sqlite %s\n",passed,sqlite3_libversion());return hue_dispatch_tests();
}
