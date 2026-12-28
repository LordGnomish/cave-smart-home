"""One-resource synthetic normalized Hue stream oracle. No transport or writes."""
from dataclasses import dataclass, replace
from enum import IntEnum


class Op(IntEnum):
    BEGIN = 1
    SNAPSHOT = 2
    EVENT = 3
    TICK = 4
    DISCONNECT = 5


@dataclass(frozen=True)
class Report:
    code: int = 1
    bridge: int = 42
    light: int = 7
    binding: int = 3
    profile: int = 1
    seq: int = 22
    expires: int = 2000
    power: int = 1
    level_known: bool = True
    level: int = 5000


@dataclass(frozen=True)
class Event:
    op: int
    epoch: int = 1
    stream_seq: int = 10
    now: int = 1100
    report: Report = Report()
    barrier: bool = True
    verified: bool = True
    clock: int = 10
    scope: int = 8


@dataclass(frozen=True)
class State:
    epoch: int = 0
    online: bool = False
    ready: bool = False
    high_water: int = 0
    accepted: int = 0
    last_obs: int = 0
    last_now: int = 0
    report: Report = Report(code=0, bridge=0, light=0, binding=0, profile=0,
                            seq=0, expires=0, power=0, level_known=False, level=0)


def valid(r: Report, now: int, last_obs: int) -> bool:
    return (r.code == 1 and (r.bridge, r.light, r.binding, r.profile) == (42, 7, 3, 1)
            and r.seq > last_obs and r.expires > now and r.power in (1, 2)
            and ((r.level_known and 0 <= r.level <= 10000)
                 or (not r.level_known and r.level == 0)))


def step(s: State, e: Event) -> State:
    # The normalized adapter supplies this clock and authenticated stream binding.
    if e.clock != 10 or e.scope != 8 or not e.verified or e.now < s.last_now:
        return replace(s, ready=False)
    s = replace(s, last_now=e.now, ready=s.ready and e.now < s.report.expires)
    if e.op == Op.TICK:
        return s
    if e.op == Op.BEGIN:
        if e.epoch <= s.epoch:
            return replace(s, ready=False)
        return replace(s, epoch=e.epoch, online=True, ready=False, high_water=0, accepted=0)
    if e.epoch < s.epoch:
        return s
    if e.epoch != s.epoch or not s.online:
        return replace(s, ready=False)
    if e.op == Op.DISCONNECT:
        return replace(s, online=False, ready=False)
    if e.op not in (Op.SNAPSHOT, Op.EVENT) or e.stream_seq <= 0:
        return replace(s, ready=False)
    old_high = s.high_water
    s = replace(s, high_water=max(s.high_water, e.stream_seq))
    if e.op == Op.SNAPSHOT:
        if not e.barrier or e.stream_seq < old_high or not valid(e.report, e.now, s.last_obs):
            return replace(s, ready=False)
    else:
        if not s.ready:
            return s
        if e.stream_seq == s.accepted:
            # Only exact copy of the last accepted envelope can be ignored; no TTL renewal.
            return s if e.report == s.report else replace(s, ready=False)
        if e.stream_seq != s.accepted + 1 or not valid(e.report, e.now, s.last_obs):
            return replace(s, ready=False)
    return replace(s, ready=True, accepted=e.stream_seq, last_obs=e.report.seq, report=e.report)


def view(s: State) -> list:
    r = s.report
    return [s.epoch, s.online, not s.ready, s.high_water, s.accepted, s.last_obs,
            r.power if s.ready else 0, r.level_known if s.ready else False,
            r.level if s.ready else 0, r.expires if s.ready else 0]


def run(events: list) -> list:
    s = State()
    for e in events:
        kwargs = dict(e)
        kwargs["report"] = Report(**kwargs.get("report", {}))
        s = step(s, Event(**kwargs))
    return view(s)
