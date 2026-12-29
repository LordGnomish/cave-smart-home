# house

The parts of the house, each in a file of its own. None of them has a network, a clock, a file or a log: what they need is handed in. So each one can be tested by itself. The program around them comes later.

- `home`: the rooms and the things, as the owner has written them down. It is read with our own proved reader (`decisions::json`), so its size, its depth and keys that stand twice are settled first. A mistake is refused with its place, such as `things[17]`, and never with a name.
