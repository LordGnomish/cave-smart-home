# What a green native proof means

The workflow `native-proof.yml` runs for every pull request and for every commit on `main`. It proves all crates in Rattle from nothing, runs their tests, and compares what it finds with the list `tests/native.tests`. A crate is one library or one program that a BUILD file names.

## What green means

- The prover has accepted every contract, for every possible input and not only for examples. The contracts are the lines with `ensures` in the sources. Those of `src/hue_lamp.rt` say:
  - A lamp is never said to be on or off if the connection, the bridge, the time, the identity or the value itself is missing.
  - Its brightness is never usable if the lamp says neither on nor off, cannot be dimmed, gives no brightness, or gives more than 10000.
  - If nothing is missing, what the lamp says is not held back.
- Those of `answer/src/lib.rt` are about who gets an answer in the house:
  - Without an open session there is one word for everything, "signed out". So nobody learns that way whether a room is there.
  - A session never lasts longer than 30 days after its last use and 180 days in all. Once it was found not open, no use and no clock opens it again, as long as the house stores what it is told to.
  - What a person may not see is in no answer and in no word on the open line, and what he may see is always there. What is only for the owner needs his yes from the last five minutes.
- Those of `json/src/lib.rt` are about a reader for JSON. Nothing comes out for more bytes or more values than the limit, and a number in hundredths is never further away than half of one. `json/README.md` says what is only tested. After the proof the workflow gives it the same 5000 documents as Python.
- Those of `hue/src/lib.rt` are about the list of lamps that is made out of the four answers of a bridge:
  - A lamp is never on or off if its device is not said to be connected, exactly once and with exactly this word. A plug is never called a lamp, and neither is what nobody knows.
  - Each line of the answer is one lamp or is counted as left out. No lamp comes out twice, and one that is left out changes nothing for the others. An answer that is too old or came over a bad connection is missing, and nothing is made up for it. That the lines of an answer are read as they were meant is only tested.
- Those of `command/src/lib.rt` are about a wish that somebody has for a lamp:
  - Nothing goes out without a session that is open, a person who may do this, and a question from our own page, and nothing goes to anything that is not a lamp.
  - A wish holds for ten seconds at most. The same number never makes a second one, and only the newest wish for a lamp goes.
  - "Done" is said only when a report from after the wish shows what was wanted. After a restart nothing that was on its way is sent again.
  - When everything is right, the wish is taken and goes. Nothing uses this decision yet.
- A function with `#[total]` never stops the program, and it always comes to an end.
- Each crate says of itself that its proof is complete: nothing is left out, and nothing is only believed.
- Each test in the list ran. The names are compared, not their number. So a name stands only once in the whole repository.
- The prover has refused at least one planted mistake for every contract. Without the mistake it had nothing to say about the file. With it, it ended with an error and named exactly this contract of exactly this function. A mistake that does not even compile is red, because it says nothing about the contract. So each contract refuses at least one wrong program. That it refuses every wrong one is not claimed. The log also shows what else each mistake breaks. That is not red.

## What green does not mean

- **It does not mean that this is for production.** The authors of [Rattle](https://github.com/anthropics/rattle) say so themselves: it is a research preview, nobody has audited its security, and it should not be deployed. Nothing in a house should depend on it.
- It does not mean that a real lamp was asked. The functions get yes or no to the question whether the connection, the bridge, the time and the identity are right. Nobody has proved who gives these answers.
- It does not mean that the contracts are the right ones. People have to read each change of a contract, also in `specs/`.
- It does not mean that the program `src/hue_lamp_main.rt` is right. It cannot break the memory, but it has no contract and no test.
- It says nothing about a file that the list calls "not proved", and it trusts the compiler, the proof checker, Bazel and the machine at GitHub.

## If you change something

- **A test, a contract or a file:** change `tests/native.tests` too. If you forget it, the script says which line is wrong. A contract needs a name and at least one planted mistake. The list names the contract and its function, so two functions of the same name in one file need different names for their contracts. The text that a mistake replaces has to stand in the file exactly once. If a macro makes the tests, write each name alone in a line, with a colon behind it.
- **A proved file that stands in `decisions/made.list`:** run `python3 -I scripts/plain_rust.py make` and commit what it writes. The programs of the house are built out of that. `decisions/README.md` says more.
- **A new folder with a BUILD file:** the script finds it. Only the list gets longer.
- **Rattle, the compiler, Bazel or `MODULE.bazel`:** change the workflow and the checksums at the top of `scripts/native_tests.py`. `bazel mod deps --lockfile_mode=update` writes the new `MODULE.bazel.lock`.

## On your own machine

You need Linux on x86-64, 16 GB of memory, and Rattle next to this repository in `../rattle`, at the commit in the workflow. The first run also proves the library of Rattle. That takes eleven minutes at GitHub and more than an hour on a small machine. RELEASE and BAZEL are the two files that the workflow fetches, and FOLDER is where Bazel keeps what is proved: `python3 scripts/native_tests.py unpack RELEASE`, then `python3 scripts/native_tests.py prove BAZEL FOLDER`.
