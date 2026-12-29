//! When the bridge is asked again, seen from outside.

use decisions::hue::{Answer, Four};
use hue_reader::Question;
use hue_reader::rounds::{Rounds, Step};

/// The order in which questions with the same moment are asked.
const ORDER: [Question; 4] =
    [Question::Devices, Question::Connections, Question::Rooms, Question::Lights];

/// After a good answer a question is due again after this long, counted from the ask.
const INTERVAL: [u64; 4] = [600_000, 30_000, 600_000, 5_000];

/// A good answer stays new enough for this long, counted from the ask.
const FRESH: [u64; 4] = [3_600_000, 90_000, 3_600_000, 15_000];

/// How long the pause after the n-th None in a row is.
fn pause_of(streak: u32) -> u64 {
    match streak {
        1 => 2_000,
        2 => 4_000,
        3 => 8_000,
        4 => 16_000,
        _ => 30_000,
    }
}

fn idx(question: Question) -> usize {
    ORDER.iter().position(|&it| it == question).unwrap()
}

/// Bytes that stand for the answer to one question, so that a mix-up shows.
fn bytes(question: Question) -> Vec<u8> {
    format!("the answer to {question:?}").into_bytes()
}

/// The answer to one question out of the four.
fn answer_of(four: Four<Answer<'_>>, question: Question) -> Answer<'_> {
    match question {
        Question::Lights => four.light,
        Question::Rooms => four.room,
        Question::Devices => four.device,
        Question::Connections => four.zigbee_connectivity,
    }
}

/// A small and simple model of the description, for the play by chance.
struct Model {
    due: [u64; 4],
    good: [Option<(u64, Vec<u8>)>; 4],
    pause_until: u64,
    streak: u32,
}

impl Model {
    fn new() -> Model {
        Model { due: [0; 4], good: [None, None, None, None], pause_until: 0, streak: 0 }
    }

    fn next(&self, now: u64) -> Step {
        let earliest = self.due.iter().copied().min().unwrap();
        if now < self.pause_until {
            return Step::WaitUntil(self.pause_until.max(earliest));
        }
        let mut best: Option<usize> = None;
        for (i, due) in self.due.iter().enumerate() {
            if *due <= now && best.is_none_or(|b| *due < self.due[b]) {
                best = Some(i);
            }
        }
        match best {
            Some(i) => Step::Ask(ORDER[i]),
            None => Step::WaitUntil(earliest),
        }
    }

    fn came(&mut self, question: Question, asked: u64, answer: Option<Vec<u8>>) {
        let i = idx(question);
        match answer {
            Some(bytes) => {
                self.due[i] = asked.saturating_add(INTERVAL[i]);
                self.good[i] = Some((asked, bytes));
                self.streak = 0;
            }
            None => {
                self.streak += 1;
                self.pause_until = asked.saturating_add(pause_of(self.streak));
                self.due[i] = self.pause_until;
            }
        }
    }

    fn answer(&self, i: usize, now: u64) -> (&[u8], bool, bool) {
        match &self.good[i] {
            Some((asked, bytes)) => (bytes.as_slice(), true, now.saturating_sub(*asked) < FRESH[i]),
            None => (&[], false, false),
        }
    }

    fn lights_asked(&self) -> Option<u64> {
        self.good[idx(Question::Lights)].as_ref().map(|it| it.0)
    }
}

/// Says whether the four answers that came out are the ones of the model.
fn check_answers(model: &Model, now: u64, got: &Four<Answer<'_>>, case: &str) {
    for (i, question) in ORDER.iter().enumerate() {
        let (bytes, good_connection, new_enough) = model.answer(i, now);
        let answer = answer_of(*got, *question);
        assert_eq!(answer.bytes, bytes, "{case}: the bytes of {question:?}");
        assert_eq!(
            answer.good_connection, good_connection,
            "{case}: good_connection of {question:?}"
        );
        assert_eq!(answer.new_enough, new_enough, "{case}: new_enough of {question:?}");
    }
}

/// A small rule of chance: one wrapping multiply and one wrapping add, nothing more.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) % n
    }
}

/// Walks the stopwatch from 0 to the horizon: asks what is due, answers by the rule, and waits
/// the delay for the answer. Hands back when each question was asked. Every WaitUntil on the way
/// is checked: after now, and with an Ask at the moment that it names.
fn walk(
    rounds: &mut Rounds,
    horizon: u64,
    delay: u64,
    answer: impl Fn(Question) -> Option<Vec<u8>>,
) -> [Vec<u64>; 4] {
    let mut now = 0u64;
    let mut times: [Vec<u64>; 4] = Default::default();
    for _ in 0..10_000 {
        if now >= horizon {
            return times;
        }
        match rounds.next(now) {
            Step::WaitUntil(moment) => {
                assert!(moment > now, "WaitUntil({moment}) at now {now}");
                assert!(matches!(rounds.next(moment), Step::Ask(_)), "no Ask at {moment}");
                now = moment;
            }
            Step::Ask(question) => {
                times[idx(question)].push(now);
                rounds.came(question, now, answer(question));
                now = now.saturating_add(delay);
            }
        }
    }
    panic!("it asks again and again, and no time goes by");
}

#[test]
fn the_types_as_they_are_declared() {
    let mut rounds = Rounds::new();
    assert_eq!(format!("{rounds:?}"), "Rounds { .. }");
    rounds.came(Question::Lights, 0, Some(b"secret".to_vec()));
    assert_eq!(format!("{rounds:?}"), "Rounds { .. }", "an answer says something about the home");
    let ask = Step::Ask(Question::Lights);
    let copied = ask;
    assert_eq!(ask, copied);
    assert_eq!(format!("{ask:?}"), "Ask(Lights)");
    assert_eq!(format!("{:?}", Step::WaitUntil(42)), "WaitUntil(42)");
}

#[test]
fn the_first_four_questions_and_their_order() {
    let mut rounds = Rounds::new();
    let mut asked: Vec<Question> = Vec::new();
    for _ in 0..4 {
        match rounds.next(0) {
            Step::Ask(q) => {
                asked.push(q);
                rounds.came(q, 0, Some(bytes(q)));
            }
            Step::WaitUntil(m) => panic!("a new Rounds waits at 0: WaitUntil({m})"),
        }
    }
    assert_eq!(asked.as_slice(), &ORDER[..], "the first four in their order");
    assert_eq!(rounds.next(0), Step::WaitUntil(5_000), "then lights is due at 5_000");
}

#[test]
fn a_question_with_a_none_comes_again_after_the_other_ones() {
    let cases = [
        ("devices", Question::Devices),
        ("connections", Question::Connections),
        ("rooms", Question::Rooms),
        ("lights", Question::Lights),
    ];
    for (name, target) in cases {
        let mut rounds = Rounds::new();
        let mut now = 0u64;
        let mut seen: Vec<Question> = Vec::new();
        let mut gave_none = false;
        while seen.len() < 5 {
            match rounds.next(now) {
                Step::Ask(question) => {
                    seen.push(question);
                    let answer = if question == target && !gave_none {
                        gave_none = true;
                        None
                    } else {
                        Some(bytes(question))
                    };
                    rounds.came(question, now, answer);
                }
                Step::WaitUntil(moment) => {
                    assert!(moment > now, "{name}: WaitUntil({moment}) at now {now}");
                    assert!(
                        matches!(rounds.next(moment), Step::Ask(_)),
                        "{name}: no Ask at {moment}"
                    );
                    now = moment;
                }
            }
        }
        let whole: Vec<Question> = ORDER.iter().copied().chain([target]).collect();
        assert_eq!(seen, whole, "{name}: the target comes again after the other ones");
    }
}

#[test]
fn one_before_and_at_the_time_of_each_question() {
    for question in ORDER {
        let name = format!("{question:?}");
        let interval = INTERVAL[idx(question)];
        let mut rounds = Rounds::new();
        rounds.came(question, 0, Some(bytes(question)));
        for other in ORDER {
            if other != question {
                rounds.came(other, 1_000_000, Some(bytes(other)));
            }
        }
        assert_eq!(
            rounds.next(interval - 1),
            Step::WaitUntil(interval),
            "{name}: one before its time"
        );
        assert_eq!(rounds.next(interval), Step::Ask(question), "{name}: at its time");
    }
}

#[test]
fn two_with_the_same_moment_and_one_with_an_earlier_moment() {
    let mut rounds = Rounds::new();
    rounds.came(Question::Devices, 0, None); // pause until 2_000, devices due 2_000
    rounds.came(Question::Connections, 0, Some(bytes(Question::Connections))); // due 30_000
    rounds.came(Question::Rooms, 0, Some(bytes(Question::Rooms))); // due 600_000
    rounds.came(Question::Lights, 25_000, Some(bytes(Question::Lights))); // due 30_000
    assert_eq!(rounds.next(1_999), Step::WaitUntil(2_000), "the pause holds all four back");
    assert_eq!(rounds.next(30_000), Step::Ask(Question::Devices), "the earlier moment comes first");
    rounds.came(Question::Devices, 30_000, Some(bytes(Question::Devices)));
    assert_eq!(
        rounds.next(30_000),
        Step::Ask(Question::Connections),
        "same moment: connections before lights"
    );
    rounds.came(Question::Connections, 30_000, Some(bytes(Question::Connections)));
    assert_eq!(rounds.next(30_000), Step::Ask(Question::Lights), "and then lights");
    rounds.came(Question::Lights, 30_000, Some(bytes(Question::Lights)));
    assert_eq!(
        rounds.next(30_000),
        Step::WaitUntil(35_000),
        "none is due: the earliest of the four moments"
    );
}

#[test]
fn one_question_that_never_works_does_not_stop_the_others() {
    let mut rounds = Rounds::new();
    let times = walk(&mut rounds, 1_200_000, 0, |question| {
        if question == Question::Lights { None } else { Some(bytes(question)) }
    });
    assert!(times[idx(Question::Lights)].len() >= 10, "lights was asked again and again");
    for question in [Question::Connections, Question::Devices, Question::Rooms] {
        let interval = INTERVAL[idx(question)];
        let waits = &times[idx(question)];
        assert!(waits.len() >= 2, "{question:?} went on");
        for pair in waits.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(
                gap >= interval,
                "{question:?}: asked again after {gap}, less than its time {interval}"
            );
            assert!(
                gap <= interval + 30_000,
                "{question:?}: waited {gap}, longer than its time and one pause"
            );
        }
    }
}

#[test]
fn a_whole_hour_with_a_bridge_that_answers_after_300_milliseconds() {
    let mut rounds = Rounds::new();
    let times = walk(&mut rounds, 3_600_000, 300, |question| Some(bytes(question)));
    assert_eq!(times[idx(Question::Lights)].len(), 720, "how often lights was asked in an hour");
    assert_eq!(
        times[idx(Question::Connections)].len(),
        120,
        "how often connections was asked in an hour"
    );
    assert_eq!(times[idx(Question::Devices)].len(), 6, "how often devices was asked in an hour");
    assert_eq!(times[idx(Question::Rooms)].len(), 6, "how often rooms was asked in an hour");
    for pair in times[idx(Question::Lights)].windows(2) {
        let gap = pair[1] - pair[0];
        assert!((5_000..=6_000).contains(&gap), "two lights were {gap} apart");
    }
}

#[test]
fn the_pause_grows_with_each_none_in_a_row_and_a_good_answer_resets_it() {
    let mut rounds = Rounds::new();
    rounds.came(Question::Devices, 0, Some(bytes(Question::Devices)));
    rounds.came(Question::Rooms, 0, Some(bytes(Question::Rooms)));
    rounds.came(Question::Connections, 400_000, Some(bytes(Question::Connections))); // due 430_000
    let mut asked = 0u64;
    for streak in 1..=7u32 {
        let name = format!("None number {streak}");
        let end = asked + pause_of(streak);
        assert_eq!(rounds.next(asked), Step::Ask(Question::Lights), "{name}");
        rounds.came(Question::Lights, asked, None);
        assert_eq!(
            rounds.next(asked),
            Step::WaitUntil(end),
            "{name}: the pause after {asked} ends at {end}"
        );
        assert_eq!(
            rounds.next(end - 1),
            Step::WaitUntil(end),
            "{name}: still paused one before the end"
        );
        asked = end;
    }
    assert_eq!(rounds.next(asked), Step::Ask(Question::Lights), "after seven Nones");
    rounds.came(Question::Lights, asked, Some(bytes(Question::Lights)));
    assert_eq!(
        rounds.next(asked),
        Step::WaitUntil(asked + 5_000),
        "a good answer sets lights due after its time"
    );
    assert_eq!(rounds.next(asked + 5_000), Step::Ask(Question::Lights));
    rounds.came(Question::Lights, asked + 5_000, None);
    assert_eq!(
        rounds.next(asked + 5_000),
        Step::WaitUntil(asked + 7_000),
        "the next None begins with 2_000 again"
    );
}

#[test]
fn the_pause_counts_nones_of_different_questions_too() {
    let cases = [
        ("devices", Question::Devices, 2_000),
        ("connections", Question::Connections, 6_000),
        ("rooms", Question::Rooms, 14_000),
        ("lights", Question::Lights, 30_000),
        ("devices again", Question::Devices, 60_000),
    ];
    let mut rounds = Rounds::new();
    let mut now = 0u64;
    for (name, question, end) in cases {
        assert_eq!(rounds.next(now), Step::Ask(question), "{name}: asked at {now}");
        rounds.came(question, now, None);
        assert_eq!(rounds.next(now), Step::WaitUntil(end), "{name}: the pause ends at {end}");
        now = end;
    }
}

#[test]
fn wait_until_names_the_later_of_the_pause_and_the_next_question() {
    let mut late = Rounds::new();
    assert_eq!(late.next(0), Step::Ask(Question::Devices));
    late.came(Question::Devices, 0, None); // pause until 2_000; the others are due at 0
    late.came(Question::Rooms, 500, Some(bytes(Question::Rooms))); // that does not end the pause
    assert_eq!(
        late.next(1_000),
        Step::WaitUntil(2_000),
        "the pause ends after the next question is due"
    );
    let mut early = Rounds::new();
    early.came(Question::Devices, 0, Some(bytes(Question::Devices)));
    early.came(Question::Connections, 0, Some(bytes(Question::Connections)));
    early.came(Question::Rooms, 0, Some(bytes(Question::Rooms)));
    assert_eq!(early.next(0), Step::Ask(Question::Lights));
    early.came(Question::Lights, 0, None); // pause until 2_000, lights due 2_000
    early.came(Question::Lights, 1_000, Some(bytes(Question::Lights))); // lights due 6_000 now
    assert_eq!(
        early.next(1_500),
        Step::WaitUntil(6_000),
        "the pause ends before the next question is due"
    );
    assert_eq!(early.next(6_000), Step::Ask(Question::Lights));
}

#[test]
fn a_none_after_a_good_answer_keeps_the_bytes_and_their_age() {
    let mut rounds = Rounds::new();
    rounds.came(Question::Devices, 0, Some(bytes(Question::Devices)));
    rounds.came(Question::Connections, 0, Some(bytes(Question::Connections)));
    rounds.came(Question::Rooms, 0, Some(bytes(Question::Rooms)));
    rounds.came(Question::Lights, 1_000, Some(b"the old answer".to_vec())); // due 6_000
    assert_eq!(rounds.next(6_000), Step::Ask(Question::Lights));
    rounds.came(Question::Lights, 6_000, None); // pause until 8_000
    assert_eq!(rounds.next(6_000), Step::WaitUntil(8_000));
    assert_eq!(rounds.next(8_000), Step::Ask(Question::Lights));
    for (name, now, new_enough) in
        [("one before the end", 15_999, true), ("at the end", 16_000, false)]
    {
        let light = rounds.answers(now).light;
        assert_eq!(
            light.bytes,
            b"the old answer".as_slice(),
            "{name}: the bytes of before are still there"
        );
        assert!(light.good_connection, "{name}");
        assert_eq!(
            light.new_enough, new_enough,
            "{name}: new_enough ends 15_000 after the good answer at 1_000"
        );
    }
}

#[test]
fn new_enough_one_before_its_end_and_at_its_end() {
    for question in ORDER {
        let name = format!("{question:?}");
        let fresh = FRESH[idx(question)];
        let mut rounds = Rounds::new();
        rounds.came(question, 0, Some(bytes(question)));
        let before = answer_of(rounds.answers(fresh - 1), question);
        assert!(before.new_enough && before.good_connection, "{name}: one before its end");
        assert_eq!(before.bytes, bytes(question).as_slice(), "{name}");
        let at = answer_of(rounds.answers(fresh), question);
        assert!(!at.new_enough, "{name}: at its end");
        assert!(
            at.good_connection && at.bytes == bytes(question).as_slice(),
            "{name}: the bytes stay at the end"
        );
    }
}

#[test]
fn without_a_good_answer_there_are_no_bytes_and_both_flags_are_false() {
    let rounds = Rounds::new();
    for now in [0u64, 1_000, u64::MAX] {
        let answers = rounds.answers(now);
        for question in ORDER {
            let a = answer_of(answers, question);
            assert!(
                a.bytes.is_empty() && !a.good_connection && !a.new_enough,
                "{question:?} at {now}"
            );
        }
    }
}

#[test]
fn each_question_gets_its_own_answer_and_a_good_one_takes_the_place_of_the_before() {
    let mut rounds = Rounds::new();
    let asked = [
        (Question::Lights, 100),
        (Question::Rooms, 200),
        (Question::Devices, 300),
        (Question::Connections, 400),
    ];
    for (question, moment) in asked {
        rounds.came(question, moment, Some(bytes(question)));
    }
    let answers = rounds.answers(1_000);
    for question in ORDER {
        let a = answer_of(answers, question);
        assert_eq!(a.bytes, bytes(question).as_slice(), "{question:?}: its own bytes");
        assert!(a.good_connection && a.new_enough, "{question:?}: its own flags");
    }
    rounds.came(Question::Rooms, 700_000, Some(b"newer".to_vec()));
    assert_eq!(
        rounds.answers(700_000).room.bytes,
        b"newer".as_slice(),
        "the newer answer takes the place"
    );
}

#[test]
fn lights_asked_is_the_moment_of_the_last_good_answer_about_the_lamps() {
    let mut rounds = Rounds::new();
    assert_eq!(rounds.lights_asked(), None, "before the first answer");
    rounds.came(Question::Lights, 500, Some(bytes(Question::Lights)));
    assert_eq!(rounds.lights_asked(), Some(500), "after a good one");
    rounds.came(Question::Lights, 5_000, None);
    assert_eq!(rounds.lights_asked(), Some(500), "after a None");
    rounds.came(Question::Connections, 30_000, Some(bytes(Question::Connections)));
    assert_eq!(rounds.lights_asked(), Some(500), "after a good answer to another question");
    rounds.came(Question::Lights, 10_000, Some(bytes(Question::Lights)));
    assert_eq!(rounds.lights_asked(), Some(10_000), "after another good one");
}

#[test]
fn wait_until_is_always_after_now_and_there_is_an_ask_at_its_moment() {
    let mut rounds = Rounds::new();
    // walk() looks at every WaitUntil on the way.
    walk(&mut rounds, 500_000, 999, |question| {
        if idx(question) % 2 == 0 { None } else { Some(bytes(question)) }
    });
}

#[test]
fn the_largest_number_does_not_stop_the_program() {
    let mut rounds = Rounds::new();
    for question in ORDER {
        rounds.came(question, u64::MAX, Some(bytes(question))); // every due is now the largest number
    }
    assert_eq!(
        rounds.next(u64::MAX - 1),
        Step::WaitUntil(u64::MAX),
        "nothing is due before the largest number"
    );
    assert_eq!(
        rounds.next(u64::MAX),
        Step::Ask(Question::Devices),
        "at the largest number all are due, devices first"
    );
    rounds.came(Question::Lights, u64::MAX, None); // the pause ends at the largest number too
    assert_eq!(
        rounds.next(u64::MAX - 1),
        Step::WaitUntil(u64::MAX),
        "the pause holds until the largest number"
    );
    assert!(matches!(rounds.next(u64::MAX), Step::Ask(_)));
    let light = rounds.answers(u64::MAX).light;
    assert_eq!(light.bytes, bytes(Question::Lights).as_slice(), "the None took no bytes away");
    assert!(
        light.good_connection && light.new_enough,
        "no time has gone by since the good answer at the largest number"
    );
}

#[test]
fn an_earlier_now_or_asked_counts_as_it_stands() {
    let mut rounds = Rounds::new();
    assert_eq!(rounds.next(1_000), Step::Ask(Question::Devices));
    rounds.came(Question::Devices, 1_000, Some(bytes(Question::Devices))); // due 601_000
    assert_eq!(
        rounds.next(500),
        Step::Ask(Question::Connections),
        "now went back and still counts"
    );
    rounds.came(Question::Connections, 200, Some(bytes(Question::Connections))); // asked went back, due 30_200
    assert_eq!(rounds.next(500), Step::Ask(Question::Rooms));
    rounds.came(Question::Rooms, 100, Some(bytes(Question::Rooms))); // due 600_100
    assert_eq!(rounds.next(500), Step::Ask(Question::Lights));
    rounds.came(Question::Lights, 50, Some(bytes(Question::Lights))); // due 5_050
    assert_eq!(rounds.next(500), Step::WaitUntil(5_050));
    assert_eq!(rounds.next(5_050), Step::Ask(Question::Lights));
    assert_eq!(rounds.lights_asked(), Some(50));
    assert!(rounds.answers(500).light.new_enough, "450 ms since the good answer");
}

#[test]
fn ten_thousand_steps_by_chance_against_a_small_model() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut rounds = Rounds::new();
    let mut model = Model::new();
    let mut now = 0u64;
    for step in 0..10_000u64 {
        let case = format!("step {step} at now {now}");
        let got = rounds.next(now);
        assert_eq!(got, model.next(now), "{case}");
        match got {
            Step::WaitUntil(moment) => {
                assert!(moment > now, "{case}: WaitUntil({moment}) is not after now");
                assert!(matches!(rounds.next(moment), Step::Ask(_)), "{case}: no Ask at {moment}");
                now = moment;
            }
            Step::Ask(question) => {
                let asked = now;
                let answer = if rng.below(4) == 0 {
                    None
                } else {
                    let len = rng.below(8) as usize;
                    Some((0..len).map(|_| rng.below(256) as u8).collect::<Vec<u8>>())
                };
                now = now.saturating_add(rng.below(10_001)); // the answer takes 0 to 10_000 ms
                rounds.came(question, asked, answer.clone());
                model.came(question, asked, answer);
            }
        }
        check_answers(&model, now, &rounds.answers(now), &case);
        assert_eq!(rounds.lights_asked(), model.lights_asked(), "{case}");
    }
}
