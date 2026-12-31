# The contract between a home and its screens, version 2

`cave-home-2`. One side is the house: whatever runs the home. The other side is a client: the panel in the browser, the app on a phone. This page says what goes over the line between them, and `home-2.json` has the examples. Both files are the same, byte for byte, in every repository that uses them, and a test there compares their checksums. Whoever wants something else writes version 3.

Version 1 (`cave-client-contract-v1`) was made for six sensors in a room. This one knows things, such as a lamp. It has a time for each of them, and it does not need the clock of the client to be right.

## The questions

Every question is a GET, goes to the address from which the client itself came, takes the session along, and is never kept by a cache.

| Question | Answer |
| --- | --- |
| `/api/home/v2/values?ask=WORD` | what the things in the whole home say |
| `/api/home/v2/values?ask=WORD&room=ID` | the same for one room |
| `/api/home/v2/names?ask=WORD` | how the rooms and the things are called, and what each thing can do |
| `/api/home/v2/changes` | a line that stays open and says when something is different |

**WORD** is invented by the client, anew for every question: 22 to 64 letters, digits, `-` or `_`, from a good source of chance. The house writes it into the answer. So the client knows that this answer was written for this question, and an old one cannot come back.

**One question at a time.** A client has at most one question for values open. Whatever makes it ask again in the meantime, such as a change, waits for the answer, and then it asks once more, not once for every change. When it gives a question up, after 10 seconds or because somebody goes away, the values in its answer do not count any more. So values that are taken were always written later than the last ones, and nobody needs a number for the order.

## Values

```json
{
  "contract": "cave-home-2", "site": "site-1", "room": "room-1", "ask": "Zm9yLXRoaXMtcXVlc3Rpb24",
  "things": [
    {"id": "lamp-1", "room": "room-1", "kind": "lamp", "age": 3, "holds": 60, "values": {"on": true, "brightness": 42.5}, "why": null},
    {"id": "lamp-2", "room": "room-1", "kind": "lamp", "age": 900, "holds": 60, "values": {"on": true, "brightness": null}, "why": "silent"},
    {"id": "air-1", "room": "room-1", "kind": "air", "age": null, "holds": null, "values": null, "why": "unseen"}
  ]
}
```

- `site` and an `id` are 1 to 64 small letters, digits, `.`, `_` or `-`, and begin with a letter or a digit. An id stays with its thing for ever, is never given to another one, and says nothing about it.
- `room` on top is the room that was asked for, or `null` for the whole home. Every thing names its room. If a room was asked for, it is that one.
- `things` has at most 256, and no id twice. The whole answer has at most 262144 bytes.
- `age` is how many seconds ago the device itself was last heard, always rounded up to a whole number, 0 to 1000000000, and `holds` for how many seconds that counts as new, 1 to 86400.
- `values` holds what the thing says: all the values of its kind, and `null` for one that it does not say. At least one is not `null`. If nothing is known at all, `age`, `holds` and `values` are all `null`.
- A value is true or false, a number, a text of at most 64 signs, or `null`, also one that comes later. It is never a list and never an object. There are at most 32 of them. The name of a value has 1 to 32 small letters, digits or `_`, and begins with a letter.
- `why` is `null` when the house stands behind the values. Otherwise it is one word that says what is wrong, and then nothing of this thing is new, however young it is. It is always there when nothing is known.

| Kind | Its values |
| --- | --- |
| `lamp` | `on`: true or false. `brightness`: 0 to 100 percent, also when it is off: that is how bright it would be |
| `air` | `temperature`: -60 to 100 °C. `humidity`: 0 to 100 percent. `co2`: 0 to 20000 ppm |

| Why | What it means |
| --- | --- |
| `silent` | the device does not answer any more |
| `apart` | the program that asks it does not run |
| `unseen` | it was not heard since the house has started |
| `unfit` | nothing of what it says can be true |

**What may come later without a version 3:** a new kind, a new value inside of `values` or `can`, a new word for `why`. A client that does not know a kind says that there is something new. It leaves out a value that it does not know, and it says "not known why" for a word that it does not know. Everywhere else a name more or less is a mistake.

## Names

```json
{
  "contract": "cave-home-2", "site": "site-1", "ask": "Zm9yLXRoaXMtcXVlc3Rpb24",
  "rooms": [{"id": "room-1", "name": "Kitchen"}],
  "things": [{"id": "lamp-1", "room": "room-1", "kind": "lamp", "name": "Ceiling", "can": {"dim_from": 1, "dim_step": 0.5}}]
}
```

- A name has 1 to 60 signs. It has no space at its ends, and no sign that cannot be seen, except an ordinary space in the middle.
- At most 64 rooms and 256 things. Every thing is in a room of this list.
- `can` says what may be done with it, in the same form as `values`. For a lamp: `dim_from`, its lowest brightness, and `dim_step`, the smallest step, both above 0 and at most 100, or both `null` when it cannot be dimmed. A client leaves out what it does not know.
- **A name belongs to a thing only when the id, the room and the kind are all the same.** Otherwise the client shows the thing without a name, lets nobody switch it, and asks for the names again, at most once a minute.

## The open line

Server-sent events, the usual form. Two of them: `changed`, with `{"rooms": ["room-1"]}`, and `here`, with `{}`. They never carry a value. `here` comes as soon as the house listens for this client, and then every 15 seconds.

The client asks for the values:

- after `changed`, and after the first word on a new line. So nothing falls between the line and the question,
- when the line has ended, because the answer says why,
- 30 seconds after the last good answer, whatever the line says. Things get old on the screen although nothing has changed, and only an answer makes them new again. So `holds` is longer than these 30 seconds, the time between two reports of the device, and 10 seconds for an answer, all together.

When no word has come for 30 seconds, the line counts as ended, also when nobody has closed it. The client opens it again after 1 second, then after 2, 4, 8, and then always after 15. The second word on a line sets that back, because a line that always ends after its first one is not well. A question that was lost is asked again after the same times, for the values and for the names, each for itself, and a good answer sets it back.

The house asks before every word whether this session may still hear it, and ends the line when it may not. The line has no place where one could go on later.

## What the house does with a question

- It answers only an open session, for a question that came from its own address, and only what this person may see. Without a session it says 401. For a room that is not there, and for a room that this person may not see, it says 403, so nobody can tell the two apart. A question in another form gets 400.
- What a person may not see is missing in all three: in the names, in the values and in the changes.
- It writes every field by its own name, from a list. It never hands on what a device has said as it stands there.
- It never sends a value that it did not hear from the device itself. It does not guess, and it does not fill in.
- **A device that only speaks when something is different** is heard for the first time when all of it was read, and from then on as long as the line to it says in time that it is alive. That a line is open is not enough. When the line broke, or something on it was missed, everything from there is `silent` until it was read again.
- When it starts, it knows nothing. Everything is `unseen` until the device was heard.

## What the client does with an answer

1. **It asks once.** It never repairs an answer, and nothing that comes here ends the program, not even a hundred thousand opening brackets. What comes for a question that is not open changes nothing, except for a no.
2. **Signed out:** status 401, a redirect, or a page (status 200 with `text/html`). **Not allowed:** status 403. Such a no is about the session and not about one question. So it always counts, also for a question that was given up, for the names and for the open line. The client forgets everything that it knew, and it is over: no other answer changes that. Whoever signs in again begins with a new client.
3. **An answer is taken** only when all of this is true: status 200, the type `application/json` (capital letters do not count, nor does what stands after a semicolon), not too many bytes, right UTF-8, also after the escapes were read, one JSON value and nothing after it, no name twice in one object, compared after the escapes were read, no whole number below -9007199254740991 or above 9007199254740991, no other number that is too large for 64 bits. A whole number is one that is written without a point and without an `e`. Signs in a text are counted as Unicode counts them. Its form is the one on this page. `site`, `room` and `ask` are the ones of the question that is open.
4. **Lost** is everything else: no network, no whole answer in 10 seconds, another status, an answer that is not taken. The client keeps what it knew, and all of it counts as old. If it knew nothing, it has nothing to show.
5. **How old a thing is:** its `age`, plus the time since the question went out. That time is the larger one of two: what a stopwatch has counted that nobody can set, and what the ordinary clock has counted. The stopwatch of some devices stands still while they sleep, and an ordinary clock can be set back. So neither of the two can make something younger. It also never gets shorter again before the next answer is taken. **After a pause nobody knows it for sure:** when the page was hidden, the app was in the background or the device slept, the client gives up the open question, everything that it knows counts as old, and it asks at once.
6. **A thing is new** when the last answer was taken, there was no pause since then, `why` is `null`, and it is younger than `holds`. Otherwise it is **old**, and it stays old until the next answer is taken. A thing that says nothing that the client knows is **unknown**. A thing of another kind is **strange**.
7. **Nobody sees an old value that looks new.** An old one says that it is old, and since when.

A client belongs to one session, and to one room or the whole home. Whoever signs in, signs out or goes to another room begins with a new one that knows nothing.
