# house

The parts of the house, each in a file of its own. None of them has a network, a clock, a file or a log: what they need is handed in. So each one can be tested by itself. The program around them comes later.

- `home`: the rooms and the things, as the owner has written them down. It is read with our own proved reader (`decisions::json`), so its size, its depth and keys that stand twice are settled first. A mistake is refused with its place, such as `things[17]`, and never with a name.
- `heard`: the last report of each thing, and every doubt about it. An older word changes nothing, and what cannot be true is a doubt that only a newer report takes away.
- `says`: the two answers of the contract `cave-home-2`, the values and the names. A room that a person may not see is missing with everything in it. No value is sent that no report had, and numbers are written exactly.
- `book`: the people, what each of them may see, the sessions, and the latest moment that the house has believed. The time of the house never goes back.
