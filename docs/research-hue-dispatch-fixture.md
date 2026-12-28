# Synthetic Hue dispatch journal boundary

Extends the existing isolated C SQLite consumption fixture at reviewed Rattle
draft head `4d115f82640c7125ab0ded1fc05a7e7f75008a89`. This is a C/SQLite
comparator, **not** Rattle FFI or a native Hue writer. No network, URLs,
credentials, external configuration, hardware or real devices are involved.
The effect target is a separate private, temporary SQLite fixture DB,
which can retain a simulated effect after the journal process dies.

The typed subset follows `src/runtime_binding.rt` (HueRuntimeAuthority,
HueRuntimeReceipt, HueRuntimeVerdict, RuntimeProposal) and
`src/lighting_intent.rt` (explicit power-off op=1/value=0 or power-on
op=2/value=1); all authority, verification and hash values are synthetic.
It does not replace, call or authenticate the existing native receipt gate.
No brightness, scenes, transitions, toggle, automatic retry or arbitrary
request is supported.

The existing consumption CAS atomically persists the original scope,
configuration/receipt/emission hash, authority revision/digest, snapshot,
lease/fence, observation sequence and deadline **plus** the typed Hue intent
and admission time. An exact historical attempt may be inspected but cannot
dispatch. A mismatch or any unresolved intent for that scope prevents a new
attempt, even with a newer observation or a non-Hue consumption path.

States:
- 0 pending: durable admitted intent, no effect claimed. A crash here leaves
  the scope unresolved; recovery does not give a new dispatch opportunity.
- 2 uncertain: a fresh exact-current check claims the one opportunity
  durably **before** the fake PUT. Recheck original persisted receipt,
  authority, epoch, strict deadline, and admission clock before effect under
  the local writer lock. Any absent, lost or ambiguous response remains
  uncertain. Restart only observes, never repeats an effect.
- 3 observed: explicit fake readback matches attempt, scope, receipt, epoch,
  policy, controller/resource/binding, value and strictly later observation
  revision, while exact authority remains current. This is not a physical
  readback or a production receipt.

If current authority invalidates a claim or no exact readback exists, this
fixture intentionally has no unlock/reset/replay procedure. A separate
operator-reviewed reconciliation design is required before a new attempt.
The journal is not external writer arbitration; a real competing HA or
bridge client is not constrained by this local SQLite lock. No claims about
actual bridge event timing, certificate/identity, authentication, durable
physical power failure, crypto/receipt signatures, hardware interlocks,
clock source or production rollback. Actual target FFI remains absent.

The existing C workflow retains all 25 consumption and 10 memory ABI
fixture cases and adds an exact count of 32 named synthetic dispatch cases.
They include typed-field mismatches, power on/off, expiry/clock substitution,
cutover/authority change, lost response, missing/stale/foreign readback,
one-shot claim, newer-attempt bypass and three actual process-death points
(after intent commit, after claim, after fake effect). This is an isolated
local journal transition exercise, not a native Rattle execution.
