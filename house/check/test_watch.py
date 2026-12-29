import hashlib
import json
from pathlib import Path
import unittest
from unittest import mock

import watch
from watch import HERE, KIND, ROOMS, SEES, Watch, home_2

ASK = "a" * 22
A_NO = b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n"


def changed(*rooms):
    return watch.CHANGED + json.dumps({"rooms": rooms}) + "\n\n"


def names_document(person="ada", ask=ASK):
    """What a right house answers to a question for the names."""
    things = []
    for room in sorted(SEES[person]):
        for thing in ROOMS[room]:
            can = {"dim_from": 10, "dim_step": 0.5} if KIND[thing] == "lamp" else {}
            things.append({"id": thing, "room": room, "kind": KIND[thing], "name": "A name", "can": can})
            if thing == "lamp-4":
                things[-1]["can"] = {"dim_from": None, "dim_step": None}
    rooms = [{"id": room, "name": "A room"} for room in sorted(SEES[person])]
    return {"contract": "cave-home-2", "site": "site-1", "ask": ask, "rooms": rooms, "things": things}


def values_document(person="ada", room=None, ask=ASK, unseen=("air-2",)):
    """What a right house answers to a question for the values, when it has not heard the unseen ones yet."""
    things = []
    for name in [room] if room else sorted(SEES[person]):
        for thing in ROOMS[name]:
            values = {"on": True, "brightness": None if thing == "lamp-4" else 50.5}
            if KIND[thing] == "air":
                values = {"temperature": 20, "humidity": 50, "co2": 500}
            things.append({"id": thing, "room": name, "kind": KIND[thing], "age": 1, "holds": 60, "values": values,
                           "why": "silent" if thing in ("lamp-11", "lamp-12") else None})
            if thing in unseen:
                things[-1].update(age=None, holds=None, values=None, why="unseen")
    return {"contract": "cave-home-2", "site": "site-1", "room": room, "ask": ask, "things": things}


def thing_in(document, thing):
    return next(one for one in document["things"] if one["id"] == thing)


class Story:
    """A watch that hears what a test tells it."""

    def __init__(self, person="ada", secrets=()):
        self.person, self.watch = person, Watch(secrets)

    def answer(self, moment, document, status=200, room=None, **head):
        """The answer to a question that went out 0.1 seconds earlier. The head is right, except for what is given."""
        body = json.dumps(document).encode()
        headers = {"content-type": "application/json", "cache-control": "no-store", "content-length": str(len(body))}
        headers.update({name.replace("_", "-"): value for name, value in head.items()})
        if "rooms" in document:
            self.watch.names(self.person, moment, ASK, status, headers, body)
        else:
            self.watch.values(self.person, moment - 0.1, moment, room, ASK, status, headers, body)

    def words(self, *words):
        for moment, text in words:
            self.watch.word(self.person, moment, text)

    def wrong(self):
        return [sentence for _, sentence in self.watch.wrong]


def fifty_seconds():
    """The right story of ada and ben, up to its last second."""
    story = Story()
    for number in range(27):
        story.watch.by_hand(0.1, 400 if number < 24 else 200, A_NO if number < 24 else A_NO.replace(b"400", b"200"))
    for story.person in SEES:
        story.words((0, HERE), (0.2, changed(*sorted(SEES[story.person]))), (15, HERE), (30, HERE), (45, HERE))
        story.answer(0.1, names_document(story.person))
        story.answer(0.1, values_document(story.person, unseen=KIND))
        for second in range(1, 50):
            story.answer(second, values_document(story.person, unseen=("air-2",) if second < 46 else ()))
        story.answer(49, values_document(story.person, "room-4", unseen=()), room="room-4")
    story.person = "ada"
    story.words((45.2, changed("room-2")))
    return story


class TheContract(unittest.TestCase):
    def test_the_page_is_the_one_that_the_panel_and_the_app_keep(self):
        """They have it byte for byte. Whoever wants something else writes version 3."""
        page = Path(home_2.__file__).with_name("home-2.md").read_bytes()
        self.assertEqual("5492a820787167a70363b1b339ee1ad38b237f800317feda3d8e0fb1e0642b91", hashlib.sha256(page).hexdigest())


class WatchTests(unittest.TestCase):
    def assert_wrong(self, sentences, story):
        """These sentences and no others, in any order. Each one is given by a part of it."""
        said = story.wrong()
        for sentence in sentences:
            self.assertEqual(1, sum(sentence in one for one in said), (sentence, said))
        self.assertEqual(len(sentences), len(said), said)

    def test_right_story_of_fifty_seconds_has_nothing_wrong_and_says_how_much_there_was(self):
        story = fifty_seconds()
        story.watch.ends(50)
        self.assert_wrong([], story)
        self.assertEqual("answers=107 words=11 noes=24", story.watch.seen())

    def test_less_than_a_right_run_is_red(self):
        more = {"answers": 108, "noes": 25, "words changed for ada": 3}
        for what, least in more.items():
            with self.subTest(what=what), mock.patch.dict(watch.LEAST, {what: least}):
                story = fifty_seconds()
                story.watch.ends(50)
                self.assert_wrong([f"only {least - 1} {what}, and a right run has at least {least}"], story)
        self.assertEqual([90, 24, 1], list(watch.LEAST.values()))

    def test_whoever_hears_nothing_says_so(self):
        story = Story()
        story.watch.ends(50)
        self.assert_wrong([*(f"{person}: no word came" for person in SEES), "only 0 answers", "only 0 noes",
                           *(f"{person}: no right answer about the whole home" for person in SEES),
                           "only 0 words changed for ada",
                           "never heard: " + ", ".join(sorted(KIND))], story)

    def test_ben_must_not_see_what_is_not_his(self):
        story = Story("ben")
        names, values = names_document("ben"), values_document("ben")
        names["rooms"].append({"id": "room-1", "name": "Kitchen"})
        names["things"].append(thing_in(names_document("ada"), "lamp-1"))
        values["things"].append(thing_in(values_document("ada"), "lamp-2"))
        story.answer(1, names)
        story.answer(2, values)
        story.words((0, HERE), (1, changed("room-2", "room-3")))
        self.assert_wrong(["names: ben must not see room-1", "names: ben must not see lamp-1",
                           "values: ben must not see lamp-2", "the line names room-2, which ben must not see"], story)

    def test_exactly_the_things_of_the_home_each_in_its_room_and_with_its_kind(self):
        for make in names_document, values_document:
            for thing, other, sentences in (
                    ("lamp-1", {"id": "lamp-13"}, ["lamp-1 is missing", "ada must not see lamp-13"]),
                    ("lamp-1", {"room": "room-2"}, ["lamp-1 is in another room"]),
                    ("air-1", {"kind": "fan"}, ["air-1 has another kind"])):
                with self.subTest(make=make, other=other):
                    story, document = Story(), make()
                    thing_in(document, thing).update(other)
                    story.answer(1, document)
                    self.assert_wrong(sentences, story)
        story, document = Story(), {**names_document("ben"), "rooms": names_document("ada")["rooms"]}
        story.answer(1, {**document, "rooms": document["rooms"][1:]})
        lost = [*ROOMS["room-1"], *ROOMS["room-2"], "room-1"]
        self.assert_wrong([f"{one} is missing" for one in lost], story)

    def test_a_room_has_only_its_own_things(self):
        for person, room, other, sentence in (
                ("ada", "room-1", {}, None), ("ben", "room-3", {"room": None}, "another room"),
                ("ada", "room-1", {"things": values_document()["things"]}, "a thing of another room"),
                ("ada", "room-3", {"things": values_document(room="room-3")["things"][1:]}, "lamp-7 is missing")):
            with self.subTest(room=room, other=other):
                story, document = Story(person), {**values_document(person, room), **other}
                story.answer(1, document, room=room)
                self.assert_wrong([sentence] if sentence else [], story)

    def test_every_thing_is_heard_in_time_and_air_2_at_45_seconds(self):
        for moment, unseen, sentences in (
                (2, ["air-2", "lamp-1"], []), (2.5, ["air-2", "lamp-1"], ["lamp-1 was not heard within two seconds"]),
                (44.5, [], ["air-2 was heard for the first time"]), (45, [], []), (47, [], []),
                (47.5, [], ["air-2 was heard for the first time"])):
            with self.subTest(moment=moment):
                story = Story()
                story.answer(moment, values_document(unseen=unseen))
                self.assert_wrong(sentences, story)
        story.watch.wrong.clear()
        story.answer(49, values_document(unseen=[]))
        self.assert_wrong([], story)

    def test_what_a_thing_says_about_itself(self):
        def values_with(thing, **other):
            document = values_document()
            thing_in(document, thing).update(other)
            return document

        def lamp(thing, brightness):
            return values_with(thing, values={"on": True, "brightness": brightness})

        for document, sentences in (
                (values_with("lamp-1", age=60), []),
                (values_with("lamp-1", age=61), ["lamp-1 is older than its holds"]),
                (values_with("lamp-11", age=61, why="unfit"), []),
                (values_with("air-1", why="apart"), ["air-1 was heard but says apart"]),
                (lamp("lamp-1", 10), []), (lamp("lamp-1", 100), []), (lamp("lamp-4", None), []),
                (lamp("lamp-1", 101), ["brightness is wrong"]),
                (lamp("lamp-1", 9.5), ["lamp-1 has a brightness below dim_from"]),
                (lamp("lamp-1", 12.25), ["lamp-1 has a brightness that is not a dim_step"]),
                (lamp("lamp-1", None), ["only lamp-4 has no brightness, and lamp-1"]),
                (lamp("lamp-4", 50), ["only lamp-4 has no brightness, and lamp-4"])):
            with self.subTest(sentences=sentences):
                story = Story()
                story.answer(0, names_document())
                story.answer(1, document)
                self.assert_wrong(sentences, story)

    def test_only_lamp_4_cannot_be_dimmed(self):
        for lamp, dim in (("lamp-4", 10), ("lamp-5", None)):
            with self.subTest(lamp=lamp):
                story, document = Story(), names_document()
                thing_in(document, lamp)["can"] = {"dim_from": dim, "dim_step": dim}
                story.answer(0, document)
                self.assert_wrong([f"only lamp-4 cannot be dimmed, and {lamp} says"], story)

    def test_nothing_gets_older_faster_than_the_clock(self):
        for age, sentences in ((14, []), (15, ["lamp-1 grew older than the clock allows"])):
            story, later = Story(), values_document()
            story.answer(1, values_document())
            thing_in(later, "lamp-1")["age"] = age
            story.answer(12, later)
            self.assert_wrong(sentences, story)

    def test_what_is_different_needs_a_word_about_its_room_in_time(self):
        """The old answer was asked for at 0.9 seconds and the new one came at 5. So the word comes from 0.9 until 6."""
        for new in ({"why": "silent"}, {"values": {"on": False, "brightness": 50.5}}):
            for moment, room, end, is_right in (
                    (0.5, "room-1", 50, False), (0.9, "room-1", 50, True), (6, "room-1", 50, True),
                    (6.5, "room-1", 50, False), (5, "room-2", 50, False), (0.5, "room-1", 5.5, True)):
                with self.subTest(new=new, moment=moment, room=room, end=end):
                    story, later = Story(), values_document()
                    thing_in(later, "lamp-1").update(new)
                    story.answer(1, values_document())
                    story.answer(5, later)
                    story.words((0, HERE), (moment, changed(room)))
                    story.watch.ends(end)
                    missing = ["ada: lamp-1 changed without a word about room-1 in time"]
                    said = [one for one in story.wrong() if "without a word" in one]
                    self.assertEqual([] if is_right else missing, said)

    def test_when_the_words_come(self):
        one = changed("room-1")
        for words, sentences in (
                ([(1, HERE)], []), ([(1.1, HERE)], ["the first word took more than a second"]),
                ([(0, one)], ["the first word is not here"]),
                ([(0, HERE), (16, HERE), (32, one)], []),
                ([(0, HERE), (16.1, one)], ["the line was quiet for more than 16 seconds"]),
                # A change right after the first word is right, and so is a word of the other kind right after a change.
                ([(0, HERE), (0.1, one), (0.6, one), (0.7, HERE)], []),
                ([(0, HERE), (0.1, one), (0.45, one)], ["two words changed are less than 0.4 seconds apart"]),
                ([(0, HERE), (0.2, one), (0.35, HERE)], ["two words here are less than 0.4 seconds apart"])):
            with self.subTest(words=words):
                story = Story()
                story.words(*words)
                self.assert_wrong(sentences, story)
        story = Story("ben")
        story.watch.opens("ben", 3)
        story.words((4, HERE))
        self.assert_wrong([], story)
        for end, sentences in ((20, []), (20.1, ["ben: the line was quiet for more than 16 seconds"])):
            story.watch.wrong.clear()
            story.watch.ends(end)
            self.assertEqual(sentences, [one for one in story.wrong() if "quiet" in one])

    def test_the_form_of_a_word(self):
        for text, sentence in (
                ("event: other\ndata: {}\n\n", "neither here nor changed"),
                (changed("room-1")[:-1], "neither here nor changed"),
                (watch.CHANGED + "[\n\n", "no JSON"),
                (watch.CHANGED + "{}\n\n", "other names than rooms"),
                (watch.CHANGED + '["rooms"]\n\n', "other names than rooms"),
                (watch.CHANGED + '{"rooms": ["room-1"], "why": null}\n\n', "other names than rooms"),
                (watch.CHANGED + '{"rooms": "room-1"}\n\n', "no rooms"),
                (changed(), "no rooms"), (changed("room-1", 1), "no rooms"),
                (changed("room-1", "room-1"), "a room stands twice in a word"),
                (changed("room-1", "room-9"), "the line names room-9, which ada must not see")):
            with self.subTest(text=text):
                story = Story()
                story.words((0, HERE), (1, text))
                self.assert_wrong([sentence], story)

    def test_the_head_of_an_answer(self):
        for document in (names_document(), values_document()):
            for head, sentence in (
                    ({"status": 201}, "the status is 201 and not 200"),
                    ({"content_type": "text/html"}, "Content-Type is not application/json"),
                    ({"cache_control": "max-age=9"}, "Cache-Control is not no-store"),
                    ({"content_length": "9"}, "Content-Length does not count the bytes"),
                    ({"content_type": "Application/JSON; charset=utf-8", "cache_control": "private, No-Store"}, None)):
                with self.subTest(head=head):
                    story = Story()
                    story.answer(1, document, **head)
                    self.assert_wrong([sentence] if sentence else [], story)

    def test_the_contract_says_no_in_its_own_words(self):
        for document, sentence in (
                ({**names_document(), "ask": "b" * 22}, "the answer to another question"),
                ({**values_document(), "ask": "b" * 22}, "the answer to another question"),
                ({**values_document(), "site": "site-2"}, "another home"),
                ({**values_document(), "more": 1}, "other names on top")):
            story = Story()
            story.answer(1, document)
            self.assert_wrong([sentence], story)

    def test_the_answer_to_a_question_by_hand(self):
        for wanted, said, sentences in (
                (400, A_NO, []), (200, A_NO.replace(b"400", b"200") + b"{}", []),
                (401, A_NO, ["wants a 401 and got 400"]), (200, A_NO, ["wants a 200 and got 400"]),
                (400, A_NO + b"why", ["the 400 says more than that"]),
                (400, A_NO[:-1], ["wants a 400 and got no status"]), (400, b"", ["wants a 400 and got no status"]),
                ("no answer", b"", []), ("no answer", A_NO, ["wants no answer and got one with 400"]),
                ("no answer", b"H", ["wants no answer and got one with no status"])):
            with self.subTest(wanted=wanted, said=said):
                story = Story()
                story.watch.by_hand(1, wanted, said)
                self.assert_wrong(sentences, story)
                self.assertEqual((wanted == 200, wanted != 200), (story.watch.answers, story.watch.noes))
        story = Story()
        story.watch.by_hand(1, 400, A_NO, "Connection reset by peer")
        story.watch.by_hand(3, "no answer", b"", "timed out")
        self.assert_wrong(["wants a 400: Connection reset by peer"], story)

    def test_no_sentence_repeats_the_word_of_a_session(self):
        secret = "Aa0_-" * 8 + "xyz"
        story = Story(secrets=["another", secret])
        story.words((0, HERE), (1, changed(secret, f"room-1 {secret} room-2")))
        story.watch.by_hand(1, 400, b"", f"another way to say {secret}")
        text = "\n".join(story.wrong())
        self.assertEqual((3, 4), (len(story.wrong()), text.count("(the word of a session)")), text)
        self.assertNotIn(secret, text)
