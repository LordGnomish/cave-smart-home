/* Included only by the synthetic consumption test executable; no network or
 * device operation. A separate fake endpoint database models an effect that
 * can survive the death of the journal process. The journal's PENDING state
 * is permanently non-replayable after restart; UNKNOWN is not success. */
static HueFixture hue_base(void){return (HueFixture){77,7,42,1050,11,22,3,3,4,8,11,1030,2,1,1};}
static Args hue_args(const HueFixture *h){Args x=base();x.hue=h;x.expires=1030;return x;}
static int hue_status(sqlite3 *db,Args x,sqlite3_int64 status){
    sqlite3_int64 n=0;
    const char *q=status==0?"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt AND status=0 AND " HUE_EXACT:
        status==2?"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt AND status=2 AND " HUE_EXACT:
        status==3?"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt AND status=3 AND " HUE_EXACT:NULL;
    return q&&count(db,q,&x,&n)&&n==1;
}
static int hue_verify(sqlite3 *db,Args x){
    sqlite3_int64 n=0;
    return count(db,"SELECT COUNT(*) FROM authority WHERE scope=:scope AND rev=:nextrev AND digest=:newhash AND consumed_snap=:snap AND consumed_sf=:sf AND consumed_obs=:obs",&x,&n)&&n==1&&
        count(db,"SELECT COUNT(*) FROM consumption WHERE attempt=:attempt AND expires=:expires AND receipt=:receipt AND emission=:emission",&x,&n)&&n==1;
}
static int hue_current(sqlite3 *db,Args x){
    sqlite3_int64 n=0;
    return x.hue&&x.hue->verified==1&&x.now>=0&&x.now<x.expires&&
        count(db,"SELECT COUNT(*) FROM consumption WHERE attempt=:attempt AND scope=:scope AND emission=:emission AND old_rev=:rev AND old_hash=:oldhash AND next_rev=:nextrev AND next_hash=:newhash AND cfg=:cfg AND cfg_hash=:cfghash AND receipt=:receipt AND snap=:snap AND sf=:sf AND lease=:lease AND lf=:lf AND obs=:obs AND expires=:expires",&x,&n)&&n==1&&
        count(db,"SELECT COUNT(*) FROM hue_intent WHERE attempt=:attempt AND admitted_at<=:now AND " HUE_EXACT,&x,&n)&&n==1&&
        count(db,"SELECT COUNT(*) FROM authority WHERE scope=:scope AND rev=:nextrev AND digest=:newhash AND cfg=:cfg AND cfg_hash=:cfghash AND receipt=:receipt AND snap=:snap AND sf=:sf AND lease=:lease AND lf=:lf AND obs=:obs AND consumed_snap=:snap AND consumed_sf=:sf AND consumed_obs=:obs AND valid_until>:now AND valid_until>=:expires AND safe=1 AND cutover=0 AND known=1",&x,&n)&&n==1&&
        count(db,"SELECT COUNT(*) FROM hue_authority WHERE " HUE_EXACT " AND policy_until>:now AND observation_expiry>:now",&x,&n)&&n==1;
}
static int fake_setup(sqlite3 *db){
    return exec_sql(db,"CREATE TABLE fake_effect(attempt TEXT PRIMARY KEY,scope INTEGER NOT NULL,receipt_id INTEGER NOT NULL,epoch INTEGER NOT NULL,policy INTEGER NOT NULL,controller INTEGER NOT NULL,physical INTEGER NOT NULL,binding INTEGER NOT NULL,observed INTEGER NOT NULL,value INTEGER NOT NULL)");
}
static int fake_count(sqlite3 *db,sqlite3_int64 expected){
    sqlite3_int64 n=0;return count(db,"SELECT COUNT(*) FROM fake_effect",NULL,&n)&&n==expected;
}
/* Fake PUT: commits only fixture values to a separate SQLite store. It is not
 * Hue HTTP, transport success or physical verification. Never invoke on recovery. */
static int fake_put(sqlite3 *fake,Args x){
    int changed=0;
    return x.obs<INT64_MAX&&mutate(fake,"INSERT INTO fake_effect VALUES(:attempt,:scope,:rid,:epoch,:policy,:controller,:physical,:binding,:obs+1,:value)",x,&changed)&&changed==1;
}
/* Observe only. Require exact identity, receipt, epoch, later revision and
 * requested value. Absence, mismatched/stale readback or lost authority mean
 * unresolved, not success. Never infer confirmation from command response. */
static int observe_fake(sqlite3 *db,sqlite3 *fake,Args x){
    if(!exec_sql(db,"BEGIN IMMEDIATE"))return -1;
    sqlite3_int64 n=0;int changed=0,result=0;
    if(!hue_status(db,x,2)||!hue_current(db,x))goto end;
    if(!count(fake,"SELECT COUNT(*) FROM fake_effect WHERE attempt=:attempt AND scope=:scope AND receipt_id=:rid AND epoch=:epoch AND policy=:policy AND controller=:controller AND physical=:physical AND binding=:binding AND observed>:obs AND value=:value",&x,&n))goto error;
    if(n==1){
        if(!mutate(db,"UPDATE hue_intent SET status=3 WHERE attempt=:attempt AND status=2 AND " HUE_EXACT,x,&changed)||changed!=1)goto error;
        result=1;
    }
end:
    if(!exec_sql(db,"COMMIT"))goto error;
    return result;
error:
    (void)exec_sql(db,"ROLLBACK");return -1;
}
/* Only a newly committed (not historical) consume is eligible. Claim it
 * durably before any effect. Hold local authority transaction through the
 * fake invocation. This proves an isolated local ordering property only,
 * never exclusion of another controller outside this DB. */
static int send_new(sqlite3 *db,sqlite3 *fake,Args x,int consume_result,int fault){
    if(consume_result!=1||!x.hue)return 0;
    if(!exec_sql(db,"BEGIN IMMEDIATE"))return -1;
    int changed=0;
    if(!hue_status(db,x,0)||!hue_current(db,x)){
        (void)exec_sql(db,"ROLLBACK");return 0;
    }
    if(!mutate(db,"UPDATE hue_intent SET status=2 WHERE attempt=:attempt AND status=0 AND " HUE_EXACT,x,&changed)||changed!=1||!exec_sql(db,"COMMIT"))goto error;
    if(fault==1)_exit(81); /* durable uncertain claim, before fake PUT */
    /* Fixture-only authority change after the durable claim. */
    if(fault==5&&!exec_sql(db,"UPDATE hue_authority SET epoch=8"))return -1;
    if(!exec_sql(db,"BEGIN IMMEDIATE"))return -1;
    if(!hue_current(db,x)||!hue_status(db,x,2)){
        (void)exec_sql(db,"ROLLBACK");return 0;
    }
    if(fault==2){(void)exec_sql(db,"ROLLBACK");return -1;} /* simulated unavailable */
    if(!fake_put(fake,x))goto error;
    if(fault==3)_exit(82); /* effect committed, no response/journal result */
    if(!exec_sql(db,"COMMIT"))goto error;
    /* Fault4 = response lost. Leave UNKNOWN, observe on separate request. */
    if(fault==4)return -1;
    return observe_fake(db,fake,x);
error:
    (void)exec_sql(db,"ROLLBACK");return -1;
}
static int fixture_open_new(sqlite3 **db,sqlite3 **fake,const char *path,const char *fakepath){
    *db=open_db(path,1);*fake=open_db(fakepath,1);
    return *db&&*fake&&setup(*db)&&fake_setup(*fake);
}
static int fixture_close(sqlite3 *db,sqlite3 *fake){return sqlite3_close(db)==SQLITE_OK&&sqlite3_close(fake)==SQLITE_OK;}
static void clean_fake_file(const char *path){
    char side[PATH_MAX+8];(void)unlink(path);
    (void)snprintf(side,sizeof side,"%s-wal",path);(void)unlink(side);
    (void)snprintf(side,sizeof side,"%s-shm",path);(void)unlink(side);
}
static int names_paths(char *dir,char *path,char *fakepath){
    if(!mkdtemp(dir))return 0;
    return snprintf(path,PATH_MAX,"%s/authority.db",dir)>0&&snprintf(fakepath,PATH_MAX,"%s/fake.db",dir)>0;
}
static int hue_dispatch_tests(void){
    unsigned passed=0;
    HueFixture h=hue_base();Args x=hue_args(&h);
    sqlite3 *db=open_db(":memory:",0),*fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    h.verified=0;CHECK("hue_unverified_denied",consume(db,x,0)==3&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.pair_epoch++;CHECK("hue_repaired_epoch_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.policy_generation++;CHECK("hue_policy_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.physical++;CHECK("hue_foreign_resource_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.binding++;CHECK("hue_wrong_binding_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.intent_seq++;CHECK("hue_wrong_intent_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.op=3;CHECK("hue_unsupported_operation_denied",consume(db,x,0)==3&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    h.op=1;h.value=0;CHECK("hue_substituted_power_denied",consume(db,x,0)==4&&verify(db,0)&&fake_count(fake,0));h=hue_base();
    CHECK("hue_exact_intent_atomically_committed",consume(db,x,0)==1&&hue_verify(db,x)&&hue_status(db,x,0)&&fake_count(fake,0));
    h.value=0;h.op=1;CHECK("hue_historical_payload_mismatch_denied",consume(db,x,0)==3&&fake_count(fake,0));h=hue_base();
    Args changed=x;changed.expires++;
    CHECK("hue_dispatch_deadline_substitution_denied",send_new(db,fake,changed,1,0)==0&&hue_status(db,x,0)&&fake_count(fake,0));
    changed=x;changed.now=x.now-1;
    CHECK("hue_backward_clock_denied",send_new(db,fake,changed,1,0)==0&&hue_status(db,x,0)&&fake_count(fake,0));
    changed=x;changed.now=x.expires;
    CHECK("hue_exact_expiry_denied",send_new(db,fake,changed,1,0)==0&&hue_status(db,x,0)&&fake_count(fake,0));
    CHECK("hue_revoked_between_admit_and_send",exec_sql(db,"UPDATE hue_authority SET epoch=8")&&send_new(db,fake,x,1,0)==0&&fake_count(fake,0));
    CHECK("hue_historical_never_sends",exec_sql(db,"UPDATE hue_authority SET epoch=7")&&send_new(db,fake,x,consume(db,x,0),0)==0&&fake_count(fake,0));
    if(!fixture_close(db,fake))return 1;

    db=open_db(":memory:",0);fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    CHECK("hue_confirm_only_observed_effect",send_new(db,fake,x,consume(db,x,0),0)==1&&hue_status(db,x,3)&&fake_count(fake,1));
    CHECK("hue_one_shot_claim",send_new(db,fake,x,1,0)==0&&fake_count(fake,1));
    if(!fixture_close(db,fake))return 1;

    db=open_db(":memory:",0);fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    h.op=1;h.value=0;
    CHECK("hue_explicit_off_exact_readback",exec_sql(db,"UPDATE hue_authority SET op=1,value=0")&&send_new(db,fake,x,consume(db,x,0),0)==1&&hue_status(db,x,3)&&fake_count(fake,1));
    h=hue_base();
    if(!fixture_close(db,fake))return 1;

    db=open_db(":memory:",0);fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    CHECK("hue_lost_response_unknown",send_new(db,fake,x,consume(db,x,0),4)==-1&&hue_status(db,x,2)&&fake_count(fake,1));
    CHECK("hue_wrong_readback_not_success",exec_sql(fake,"UPDATE fake_effect SET value=0")&&observe_fake(db,fake,x)==0&&hue_status(db,x,2));
    CHECK("hue_stale_readback_not_success",exec_sql(fake,"UPDATE fake_effect SET value=1,observed=101")&&observe_fake(db,fake,x)==0&&hue_status(db,x,2));
    CHECK("hue_foreign_readback_not_success",exec_sql(fake,"UPDATE fake_effect SET observed=102,epoch=8")&&observe_fake(db,fake,x)==0&&hue_status(db,x,2));
    CHECK("hue_exact_readback_resolves_without_replay",exec_sql(fake,"UPDATE fake_effect SET epoch=7")&&observe_fake(db,fake,x)==1&&hue_status(db,x,3)&&fake_count(fake,1));
    if(!fixture_close(db,fake))return 1;

    db=open_db(":memory:",0);fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    CHECK("hue_revoked_after_claim_before_effect",send_new(db,fake,x,consume(db,x,0),5)==0&&hue_status(db,x,2)&&fake_count(fake,0));
    if(!fixture_close(db,fake))return 1;

    db=open_db(":memory:",0);fake=open_db(":memory:",0);
    if(!db||!fake||!setup(db)||!fake_setup(fake))return 1;
    CHECK("hue_unavailable_effect_remains_unknown",send_new(db,fake,x,consume(db,x,0),2)==-1&&hue_status(db,x,2)&&fake_count(fake,0));
    CHECK("hue_readback_absent_stays_unknown",observe_fake(db,fake,x)==0&&hue_status(db,x,2)&&fake_count(fake,0));
    /* A newer independently supplied authority/snapshot cannot reopen an
     * unresolved scope. This is deliberately stricter than same-ID replay. */
    HueFixture h2=h;h2.intent_seq=12;h2.receipt_id=78;
    Args z=x;z.hue=&h2;z.attempt="attempt-next";z.rev=31;z.oldhash=B64;z.newhash=A64;z.emission=C64;z.receipt=E64;z.snap=12;z.sf=22;z.obs=102;
    CHECK("hue_newer_attempt_blocked_while_uncertain",exec_sql(db,"UPDATE authority SET receipt='" E64 "',snap=12,sf=22,obs=102;UPDATE hue_authority SET receipt_id=78,intent_seq=12")&&consume(db,z,0)==4&&fake_count(fake,0));
    z.hue=NULL;
    CHECK("hue_plain_consumption_cannot_bypass_uncertain_scope",consume(db,z,0)==4&&fake_count(fake,0));
    if(!fixture_close(db,fake))return 1;

    for(int fault=0;fault<=3;fault++){
        if(fault==2)continue;
        char dir[]="/tmp/cave-hue-dispatch-XXXXXX",path[PATH_MAX],fakepath[PATH_MAX];
        if(!names_paths(dir,path,fakepath)||!fixture_open_new(&db,&fake,path,fakepath)||!fixture_close(db,fake))return 1;
        pid_t pid=fork();
        if(pid==0){
            sqlite3 *a=open_db(path,1),*f=open_db(fakepath,1);if(!a||!f)_exit(99);
            if(fault==0){(void)consume(a,x,3);_exit(99);}
            (void)send_new(a,f,x,consume(a,x,0),fault);_exit(99);
        }
        int status=0,expected=fault==0?78:fault==1?81:82;
        if(pid<0||waitpid(pid,&status,0)!=pid||!WIFEXITED(status)||WEXITSTATUS(status)!=expected)return 1;
        db=open_db(path,1);fake=open_db(fakepath,1);if(!db||!fake)return 1;
        int historical=consume(db,x,0);
        if(fault==0){
            CHECK("hue_crash_after_admit_before_claim_no_replay",historical==2&&hue_status(db,x,0)&&send_new(db,fake,x,historical,0)==0&&observe_fake(db,fake,x)==0&&fake_count(fake,0));
        }else if(fault==1){
            CHECK("hue_crash_after_claim_before_effect_no_replay",historical==2&&hue_status(db,x,2)&&send_new(db,fake,x,historical,0)==0&&observe_fake(db,fake,x)==0&&fake_count(fake,0));
        }else{
            CHECK("hue_crash_after_fake_effect_no_replay",historical==2&&hue_status(db,x,2)&&send_new(db,fake,x,historical,0)==0&&fake_count(fake,1));
            CHECK("hue_restart_observes_exact_effect_only",observe_fake(db,fake,x)==1&&hue_status(db,x,3)&&fake_count(fake,1));
        }
        if(!fixture_close(db,fake))return 1;
        clean_fake_file(path);clean_fake_file(fakepath);if(rmdir(dir)!=0)return 1;
    }
    printf("%u synthetic Hue dispatch tests passed; fake SQLite endpoint only\n",passed);
    return passed==32?0:1;
}
