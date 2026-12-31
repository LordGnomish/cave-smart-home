use house::heard::Moment;
use house::measure::Measure;

fn remembered(measure: &Measure) -> usize {
    let text = format!("{measure:?}");
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or_else(|_| panic!("case debug: no single address count in {text}"))
}

#[derive(Clone, Copy)]
struct Reserve {
    tokens: u64,
    capacity: u64,
    period: Moment,
    marked_at: Moment,
}

impl Reserve {
    fn new(capacity: u64, period: Moment) -> Self {
        Self { tokens: capacity, capacity, period, marked_at: 0 }
    }

    fn refill(&mut self, now: Moment) {
        if self.tokens == self.capacity {
            self.marked_at = now;
            return;
        }
        let whole = now.saturating_sub(self.marked_at) / self.period;
        if whole == 0 {
            return;
        }
        let room = self.capacity - self.tokens;
        if whole >= room {
            self.tokens = self.capacity;
            self.marked_at = now;
        } else {
            self.tokens += whole;
            self.marked_at += whole * self.period;
        }
    }
}

struct Model {
    latest: Moment,
    all: Reserve,
    addresses: Vec<Reserve>,
}

impl Model {
    fn new() -> Self {
        Self { latest: 0, all: Reserve::new(30, 100), addresses: vec![Reserve::new(10, 500); 300] }
    }

    fn lets(&mut self, index: usize, now: Moment) -> bool {
        let now = now.max(self.latest);
        self.latest = now;
        self.all.refill(now);
        self.addresses[index].refill(now);
        if self.all.tokens == 0 || self.addresses[index].tokens == 0 {
            return false;
        }
        self.all.tokens -= 1;
        self.addresses[index].tokens -= 1;
        true
    }
}

struct Chance(u64);

impl Chance {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
}

#[test]
fn one_address_uses_ten_and_refills_one() {
    let mut measure = Measure::new();
    for question in 1..=10 {
        assert!(measure.lets("one", 0), "case ten-at-once: question {question} was refused");
    }
    assert!(!measure.lets("one", 0), "case ten-at-once: eleventh was let");
    assert!(!measure.lets("one", 499), "case refill-boundary: 499 was let");
    assert!(measure.lets("one", 500), "case refill-boundary: 500 was refused");
    assert!(!measure.lets("one", 500), "case refill-boundary: a second token appeared at 500");
}

#[test]
fn denied_questions_do_not_delay_refill() {
    let mut plain = Measure::new();
    let mut bothered = Measure::new();
    for _ in 0..10 {
        assert!(plain.lets("one", 0) && bothered.lets("one", 0), "case denied-cost: setup");
    }
    for now in 1..=100 {
        assert!(!bothered.lets("one", now), "case denied-cost: question at {now} was unexpectedly let");
    }
    assert!(!plain.lets("one", 499) && !bothered.lets("one", 499), "case denied-cost: 499");
    let expected = plain.lets("one", 500);
    let actual = bothered.lets("one", 500);
    assert!(expected && actual, "case denied-cost: refills differ at 500");
    assert!(!plain.lets("one", 500) && !bothered.lets("one", 500), "case denied-cost: second at 500");
}

#[test]
fn steady_and_fast_addresses_obey_the_local_rate() {
    const HOUR: Moment = 3_600_000;
    let mut steady = Measure::new();
    for now in (0..=HOUR).step_by(500) {
        assert!(steady.lets("steady", now), "case every-500: refused at {now}");
    }

    let mut fast = Measure::new();
    let mut answered = 0_u64;
    let mut refused = false;
    for now in (0..=HOUR).step_by(400) {
        if fast.lets("fast", now) {
            answered += 1;
        } else {
            refused = true;
        }
    }
    assert!(refused, "case every-400: never refused");
    assert!(answered <= 10 + HOUR / 500, "case every-400: {answered} lets exceed the long-run rate");
}

#[test]
fn four_addresses_share_thirty_and_one_refill() {
    let names = ["a", "b", "c", "d"];
    for first in 0..names.len() {
        let mut measure = Measure::new();
        let mut answered = 0;
        for _ in 0..10 {
            for name in names {
                if measure.lets(name, 0) {
                    answered += 1;
                }
            }
        }
        assert!(answered == 30, "case shared-30-first-{first}: {answered} were let");
        for offset in 0..names.len() {
            let which = (first + offset) % names.len();
            let actual = measure.lets(names[which], 100);
            assert!(actual == (offset == 0), "case shared-refill-first-{first}: address {which}");
        }
    }
}

#[test]
fn a_denial_does_not_cost_the_other_reserve() {
    let mut plain = Measure::new();
    let mut tested = Measure::new();
    for measure in [&mut plain, &mut tested] {
        assert!(measure.lets("target", 0), "case global-denial: target setup");
        for (address, count) in [("other-a", 10), ("other-b", 10), ("other-c", 9)] {
            for _ in 0..count {
                assert!(measure.lets(address, 0), "case global-denial: draining setup");
            }
        }
    }
    assert!(!tested.lets("target", 0), "case global-denial: should be denied");
    for now in (100..=2_000).step_by(100) {
        let expected = plain.lets("target", now);
        let actual = tested.lets("target", now);
        assert!(actual == expected, "case global-denial: behavior changed at {now}");
    }

    let mut local = Measure::new();
    for _ in 0..10 {
        assert!(local.lets("empty", 0), "case local-denial: setup");
    }
    assert!(!local.lets("empty", 0), "case local-denial: eleventh was let");
    for address in ["next-a", "next-b"] {
        for question in 0..10 {
            assert!(local.lets(address, 0), "case local-denial: {address} question {question}");
        }
    }
}

#[test]
fn a_full_address_is_forgotten_on_the_next_call() {
    let mut measure = Measure::new();
    assert!(remembered(&measure) == 0, "case forget-full: new measure");
    assert!(measure.lets("gone", 0), "case forget-full: first question");
    assert!(remembered(&measure) == 1, "case forget-full: after first question");
    assert!(measure.lets("other", 501), "case forget-full: other question");
    assert!(remembered(&measure) == 1, "case forget-full: full address was retained");
}

#[test]
fn a_thousand_addresses_stay_bounded_and_a_late_one_can_enter() {
    let mut measure = Measure::new();
    for round in 0..20 {
        let now: Moment = round * 10;
        for index in 0..1_000 {
            let address = format!("address-{index}");
            let _ = measure.lets(&address, now);
            let count = remembered(&measure);
            assert!(count <= 40, "case many-addresses: {count} at round {round}, address {index}");
        }
    }
    assert!(!measure.lets("early", 199), "case many-addresses: shared reserve was not empty at 199");
    assert!(measure.lets("late", 200), "case many-addresses: new address refused at 200");
}

/// Nothing is wasted here: each address asks just often enough to be remembered until the end, and the reserve of all is
/// full again when the last thirty come.
#[test]
fn whoever_plans_it_well_is_remembered_with_43_addresses_and_that_is_below_the_fixed_end_of_64() {
    let mut measure = Measure::new();
    let end: Moment = 10_000;
    let before = [(4_700, 10), (3_700, 8), (2_900, 6), (2_300, 5), (1_800, 4), (1_400, 3), (1_100, 3)];
    let twice = [(800, 2), (800, 2)];
    let once = [(400, 1); 4];
    for (number, (earlier, times)) in before.into_iter().chain(twice).chain(once).enumerate() {
        for _ in 0..times {
            assert!(measure.lets(&format!("planned-{number}"), end - earlier), "case planned-{number}");
        }
    }
    for number in 0..30 {
        assert!(measure.lets(&format!("last-{number}"), end), "case last-{number}");
    }
    assert_eq!(remembered(&measure), 43, "case planned");
}

#[test]
fn overlong_addresses_are_refused_without_side_effects() {
    let utf8_64 = "é".repeat(32);
    let utf8_65 = format!("{utf8_64}x");
    let cases = [
        ("empty", String::new(), true),
        ("64-ascii", "a".repeat(64), true),
        ("65-ascii", "b".repeat(65), false),
        ("64-utf8", utf8_64, true),
        ("65-utf8", utf8_65, false),
    ];
    for (word, address, expected) in cases {
        let mut measure = Measure::new();
        let actual = measure.lets(&address, 0);
        assert!(actual == expected, "case length-{word}: got {actual}");
    }

    let mut measure = Measure::new();
    let known = "k".repeat(64);
    let too_long = "l".repeat(65);
    assert!(measure.lets(&known, 0), "case overlong-no-change: known first");
    assert!(!measure.lets(&too_long, 0), "case overlong-no-change: 65 bytes were let");
    for question in 1..10 {
        assert!(measure.lets(&known, 0), "case overlong-no-change: known question {question}");
    }
    assert!(!measure.lets(&known, 0), "case overlong-no-change: known eleventh");
    for address in ["other-a", "other-b"] {
        for question in 0..10 {
            assert!(measure.lets(address, 0), "case overlong-no-change: {address} question {question}");
        }
    }
    assert!(remembered(&measure) == 3, "case overlong-no-change: overlong address was remembered");
}

#[test]
fn backward_moments_do_not_create_tokens() {
    const HOUR: Moment = 3_600_000;
    let base = 2 * HOUR;
    let cases = [("second", base - 1_000), ("hour", base - HOUR), ("zero", 0)];
    for (word, backward) in cases {
        let mut measure = Measure::new();
        for address in ["a", "b", "c"] {
            for _ in 0..10 {
                assert!(measure.lets(address, base), "case backward-{word}: setup");
            }
        }
        assert!(!measure.lets("a", backward), "case backward-{word}: local reserve increased");
        assert!(!measure.lets("new", backward), "case backward-{word}: shared reserve increased");
        assert!(!measure.lets("a", base + 499), "case backward-{word}: early refill");
        assert!(measure.lets("a", base + 500), "case backward-{word}: refill at 500 missing");
        assert!(!measure.lets("a", base + 500), "case backward-{word}: extra refill at 500");
    }
}

#[test]
fn the_largest_moment_is_usable() {
    let mut measure = Measure::new();
    for question in 0..10 {
        assert!(measure.lets("last", Moment::MAX), "case largest-moment: question {question}");
    }
    assert!(!measure.lets("last", Moment::MAX), "case largest-moment: eleventh");
    assert!(!measure.lets("last", 0), "case largest-moment: zero went behind the latest moment");
    assert!(!measure.lets("last", Moment::MAX), "case largest-moment: extra token at maximum");
}

#[test]
fn ten_thousand_deterministic_random_questions_match_a_small_model() {
    let mut measure = Measure::new();
    let mut model = Model::new();
    let mut chance = Chance(0x6a09_e667_f3bc_c909);
    let mut clock: Moment = 4_000_000;
    let (mut let_in, mut refused) = (0, 0);
    for step in 0..10_000 {
        // Mostly faster than both reserves come back, so both of them are empty again and again.
        clock += if (chance.roll() >> 33) % 100 == 0 { 3_000 } else { (chance.roll() >> 33) % 40 };
        let now = if (chance.roll() >> 33) % 40 == 0 { clock - 5_000 } else { clock };
        // Every second question comes from one of five addresses, and the others from all three hundred.
        let among = if chance.roll() >> 63 == 0 { 5 } else { 300 };
        let index = ((chance.roll() >> 33) % among) as usize;
        let expected = model.lets(index, now);
        let actual = measure.lets(&format!("address-{index}"), now);
        assert!(actual == expected, "case random-{step}: address {index}, now {now}, expected {expected}");
        if actual { let_in += 1 } else { refused += 1 }
    }
    assert!(let_in > 1_000 && refused > 1_000, "case random: {let_in} let in and {refused} refused say too little");
}
