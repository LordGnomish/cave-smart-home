import json
from pathlib import Path
# View [epoch, online, needs_snapshot, high_water, accepted, last_obs,
# reported_power, level_known, level, expires]. Expected independent literals.
def e(op, epoch=1, seq=10, now=1100, report=None, **kw):
    d=dict(op=op,epoch=epoch,stream_seq=seq,now=now,**kw)
    if report is not None:d["report"]=report
    return d
B=e(1); S=e(2); U=e(3,seq=11,now=1200,report={"seq":23,"power":2,"expires":2200})
D=e(5,now=1250); R=e(1,epoch=2,now=1300)
N=e(2,epoch=2,seq=1,now=1350,report={"seq":24,"expires":2400})
def v(epoch=1,online=True,need=False,high=10,accepted=10,obs=22,power=1,known=True,level=5000,exp=2000):
    return [epoch,online,need,high,accepted,obs,power,known,level,exp]
def bad(epoch=1,online=True,high=10,accepted=10,obs=22):
    return v(epoch,online,True,high,accepted,obs,0,False,0,0)
cases=[]
def a(name,events,expected):cases.append(dict(name=name,events=events,expected=expected))
a("no_session_event",[U],bad(0,False,0,0,0))
a("begin_masks",[B],bad(high=0,accepted=0,obs=0))
a("event_before_snapshot",[B,U],bad(high=11,accepted=0,obs=0))
a("snapshot_after_early_event_barrier",[B,U,e(2,seq=11,now=1250,report={"seq":24,"expires":2400})],v(high=11,accepted=11,obs=24,exp=2400))
a("snapshot_before_high_water_denied",[B,U,e(2,seq=10,now=1250)],bad(high=11,accepted=0,obs=0))
a("initial_snapshot",[B,S],v())
a("next_event",[B,S,U],v(high=11,accepted=11,obs=23,power=2,exp=2200))
a("exact_duplicate_no_ttl_renewal",[B,S,U,e(3,seq=11,now=1300,report=U["report"])],v(high=11,accepted=11,obs=23,power=2,exp=2200))
a("duplicate_changed_expiry_denied",[B,S,U,e(3,seq=11,now=1300,report={"seq":23,"power":2,"expires":2300})],bad(high=11,accepted=11,obs=23))
a("older_stream_sequence_denied",[B,S,U,e(3,seq=10,now=1300)],bad(high=11,accepted=11,obs=23))
a("gap_denied",[B,S,e(3,seq=12,now=1200,report={"seq":24,"expires":2400})],bad(high=12))
a("missing_stream_sequence_denied",[B,S,e(3,seq=0,now=1200)],bad())
a("gap_does_not_heal_with_event",[B,S,e(3,seq=12,now=1200),e(3,seq=13,now=1300,report={"seq":24,"expires":2400})],bad(high=13))
a("gap_fresh_barrier_resnapshot",[B,S,e(3,seq=12,now=1200),e(2,seq=12,now=1250,report={"seq":24,"expires":2400})],v(high=12,accepted=12,obs=24,exp=2400))
a("disconnect_masks",[B,S,D],bad(online=False))
a("same_epoch_reconnect_denied",[B,S,D,e(1,now=1300)],bad(online=False))
a("new_epoch_requires_snapshot",[B,S,D,R],bad(epoch=2,high=0,accepted=0))
a("old_epoch_event_ignored",[B,S,D,R,e(3,seq=11,now=1320,report={"seq":23,"expires":2400})],bad(epoch=2,high=0,accepted=0))
a("reconnect_resnapshot",[B,S,D,R,N],v(epoch=2,high=1,accepted=1,obs=24,exp=2400))
a("old_epoch_does_not_change_fresh",[B,S,D,R,N,e(3,now=1400,report={"seq":25,"power":2,"expires":2500})],v(epoch=2,high=1,accepted=1,obs=24,exp=2400))
a("future_epoch_without_begin_denied",[B,S,e(3,epoch=2,now=1200)],bad())
a("snapshot_without_barrier_denied",[B,e(2,barrier=False)],bad(accepted=0,obs=0))
a("old_global_observation_after_reconnect_denied",[B,S,D,R,e(2,epoch=2,seq=1,now=1350,report={"seq":22,"expires":2400})],bad(epoch=2,high=1,accepted=0))
a("backwards_clock_denied",[B,S,e(4,now=1099)],bad())
a("ttl_before_boundary",[B,S,e(4,now=1999)],v())
a("ttl_equal_boundary_masks",[B,S,e(4,now=2000)],bad())
a("stale_duplicate_cannot_revive",[B,S,e(3,now=2000)],bad())
a("expired_event_at_arrival",[B,S,e(3,seq=11,now=1200,report={"seq":23,"expires":1200})],bad(high=11))
a("wrong_resource_denied",[B,S,e(3,seq=11,report={"seq":23,"light":99})],bad(high=11))
a("normalized_denial_denied",[B,S,e(3,seq=11,report={"seq":23,"code":3})],bad(high=11))
a("new_stream_old_observation_denied",[B,S,e(3,seq=11,report={"seq":22})],bad(high=11))
a("clock_scope_binding_denied",[B,S,e(3,seq=11,scope=9,report={"seq":23})],bad())
a("unverified_stream_denied",[B,S,e(3,seq=11,verified=False,report={"seq":23})],bad())
a("power_off_retained_zero_event",[B,S,e(3,seq=11,report={"seq":23,"power":1,"level":0})],v(high=11,accepted=11,obs=23,level=0))
a("missing_level_not_inferred",[B,S,e(3,seq=11,report={"seq":23,"power":2,"level_known":False,"level":0})],v(high=11,accepted=11,obs=23,power=2,known=False,level=0))
a("unknown_power_denied",[B,S,e(3,seq=11,report={"seq":23,"power":0})],bad(high=11))
a("unknown_level_nonzero_denied",[B,S,e(3,seq=11,report={"seq":23,"level_known":False,"level":1})],bad(high=11))
a("restart_then_old_snapshot_denied",[B,S,R,e(2,epoch=1,seq=11,now=1320,report={"seq":23,"expires":2400})],bad(epoch=2,high=0,accepted=0))
MAX=18446744073709551615
a("max_stream_anchor_duplicate_safe",[B,e(2,seq=MAX),e(3,seq=MAX,now=1200)],v(high=MAX,accepted=MAX))
a("max_stream_anchor_old_event_denied",[B,e(2,seq=MAX),e(3,seq=MAX-1,now=1200)],bad(high=MAX,accepted=MAX))
out={"schema":1,"contract":"normalized HueBoundResult synthetic stream envelope; local epoch and sequence, not Hue SSE identity",
"view_fields":["epoch","online","needs_snapshot","high_water","accepted_stream_seq","last_observation_seq","reported_power_class","brightness_usable","brightness_basis_points","expires"],"cases":cases}
Path(__file__).with_name("fixtures.json").write_text(json.dumps(out,indent=2)+"\n")
