# house

The parts of the house, each in a file of its own. Most of them have no network, no clock, no file and no log: what they need is handed in, so each one can be tested by itself. The program around them comes later.

- `home`: the rooms and the things, as the owner has written them down. It is read with our own proved reader (`decisions::json`), so its size, its depth and keys that stand twice are settled first. A mistake is refused with its place, such as `things[17]`, and never with a name.
- `heard`: the last report of each thing, and every doubt about it. An older word changes nothing, and what cannot be true is a doubt that only a newer report takes away.
- `says`: the two answers of the contract `cave-home-2`, the values and the names. A room that a person may not see is missing with everything in it. No value is sent that no report had, and numbers are written exactly.
- `question`: what a question is, which session it names, and whether it comes from our own page or app. It says these three things and decides nothing.
- `book`: the people, what each of them may see, the sessions, and the latest moment that the house has believed. The time of the house never goes back. For each question it gives out one thing, what it has found. Nobody else can make one, and after the next look at the clock it is worth nothing.
- `line`: which word goes out on an open line, and when. Before each word the proved decision is asked again. `Places` counts the open lines.
- `settings`: what the owner has written down for the program: our own address, the port, the file of the book, and which home it is. A refusal names the place and says how it has to look, and never what stands there.
- `invented`: a home that does not exist, with twelve lamps and three thermometers that speak like real ones. With it two people can try the panel and the app before anything touches a real lamp.

All of them come together in one place, which touches nothing of the machine either:

- `inside`: all that the house knows, and one step for each question. It looks at the clock, the session and the right, writes down what becomes of the session, and only then it answers.

Two parts touch the machine, and each one only one thing of it:

- `wire`: one question and one answer over one connection that somebody else has taken, with a bound for everything that comes in.
- `keep`: one text in one file. After a crash at any moment the old text is there or the new one, whole, and only one program holds it.

Each part was written by one of two developers, and its tests in `tests/` by the other one, from the same description and without seeing the program.
