# house

The parts of the house, each in a file of its own. None of them has a network, a clock, a file or a log: what they need is handed in. So each one can be tested by itself. The program around them comes later.

- `home`: the rooms and the things, as the owner has written them down. It is read with our own proved reader (`decisions::json`), so its size, its depth and keys that stand twice are settled first. A mistake is refused with its place, such as `things[17]`, and never with a name.
- `heard`: the last report of each thing, and every doubt about it. An older word changes nothing, and what cannot be true is a doubt that only a newer report takes away.
- `says`: the two answers of the contract `cave-home-2`, the values and the names. A room that a person may not see is missing with everything in it. No value is sent that no report had, and numbers are written exactly.
<<<<<<< HEAD
- `question`: what a question is, which session it names, and whether it comes from our own page or app. It says these three things and decides nothing.
=======
- `line`: which word goes out on an open line, and when. Before each word the proved decision is asked again. `Places` counts the open lines.
>>>>>>> 8ffbd1c76d5d772885e4688b73392061460a2e44
