# house

The parts of the house, each in a file of its own. Most of them have no network, no clock, no file and no log: what they need is handed in, so each one can be tested by itself. The program around them stands below.

- `home`: the rooms and the things, as the owner has written them down. It is read with our own proved reader (`decisions::json`), so its size, its depth and keys that stand twice are settled first. A mistake is refused with its place, such as `things[17]`, and never with a name.
- `heard`: the last report of each thing, and every doubt about it. An older word changes nothing, and what cannot be true is a doubt that only a newer report takes away.
- `says`: the two answers of the contract `cave-home-2`, the values and the names. A room that a person may not see is missing with everything in it. No value is sent that no report had, and numbers are written exactly.
- `question`: what a question is, which session it names, and whether it comes from our own page or app. It says these three things and decides nothing.
- `passkey`: what a browser is asked for when somebody brings a passkey, signs in or says yes, and whether its answer is right. The library `webauthn-rs` checks the answer. This part looks itself at what the library leaves out, such as a page that stands inside of another one, and it says nothing about who may do what.
- `measure`: how often somebody may knock at the door who has not signed in. Each address has a reserve, and so have all together. No more than 64 addresses are remembered.
- `ticket`: what the house has asked a device, until its signature comes. Each ticket is good for one try and for a few minutes.
- `link`: how a new device gets in. The owner asks for a link, both screens show the same six digits, he accepts, and the first signature makes the key count. After a few minutes, five wrong tries or the end of his session a link is dead.
- `two_files`: the book, and a second file on another disk that says which book is the last one. So a backup that is put back is noticed.
- `asks`: what is asked at the door, from the name of a question and its body to one of sixteen questions. Whatever has another form is no question.
- `written`: the book as it stands on the disk: people with their keys, what each of them may see, and who has signed in. It knows the text and decides nothing. A refusal names the place and never what stands there.
- `door_says`: the answers of the door as texts, and the words, marks, digits and ids in them.
- `book_2`: that book while the house runs, and what the door does in it: somebody signs in, says yes, gets a key or loses one. All of such a step happens, or nothing. The time of the house never goes back. For each question the book gives out one thing, what it has found. Nobody else can make one, and after the next look at the clock it is worth nothing.
- `forms`: the forms of the small texts that these parts hand to each other.
- `door`: the parts of the door together. Somebody signs in, brings a new device, or is the owner and lets people in and out. It answers each of the sixteen questions, and when one step goes wrong, nothing is half done.
- `line`: which word goes out on an open line, and when. Before each word the proved decision is asked again. `Places` counts the open lines.
- `settings`: what the owner has written down for the program: our own address, the port, the two files of the book, a socket for the machine itself, and which home it is, with its readers. A refusal names the place and says how it has to look, and never what stands there.
- `told`: what a reader says over its connection, one word in a line. A line, the things and the numbers have a bound, and after one wrong line nothing of it counts any more.
- `well`: whether the house is well, and the one line that says so. It remembers whether each reader is here and when it was heard, so nobody has to be asked for that.
- `invented`: a home that does not exist, with twelve lamps and three thermometers that speak like real ones. With it two people can try the panel and the app before anything touches a real lamp.

All of them come together in one place, which touches nothing of the machine either:

- `inside`: all that the house knows, and one step for each question. It looks at the clock, the session and the right, writes down what becomes of the session, and only then it answers. A question at the door is such a step too. What the door has changed is on the disk before anybody hears of it.

Two parts touch the machine, and each one only one thing of it:

- `wire`: one question and one answer over one connection that somebody else has taken, with a bound for everything that comes in.
- `keep`: one text in one file. After a crash at any moment the old text is there or the new one, whole, and only one program holds it.
- `folder`: the one rule for a safe folder, and the open folder itself that everything goes through.

## The program

`house run SETTINGS` answers on 127.0.0.1 and nowhere else. The encrypted connection stands in front of it. It carries bytes and decides nothing: each question is one step of `inside`, under one lock. `SETTINGS` is the way to a file with one JSON object. `address` is what a browser sees, and `port` is where the program listens. `book` is the whole way to the book, and `last_book` is the one to a second file. Both belong to the user of the program, and nobody else may read them or write into their folders. `machine` is the whole way to a socket for what the owner says at the machine itself.

```json
{"address": "https://home.example.com", "port": 8080, "book": "/srv/house/book.json",
 "last_book": "/srv/last/last.json", "machine": "/run/house-machine/machine", "home": "invented"}
```

- **One rule for a safe folder.** The house leaves something in five places: the book, its second file, the socket `machine`, the socket of the readers, and the note that the clock was set. The folder of each of them is plain: the way begins at the top, and no part of it is a link. The folder belongs to the user of the program or to root, and so does each one above it. Nobody else can write in any of them, but above the folder a folder with the sticky bit is right, as `/tmp` has it. What is stricter stays as it is: the folders of the book and of the second file belong to the user of the program, and nobody else may enter the folder of the socket `machine`. Everything the house makes in such a folder goes through the open folder itself, as `/proc/self/fd/…`, so nobody can put another folder in its place.

- **A book out of a backup is noticed.** Somebody whose key was taken away would stand in it again. The second file says which book is the last one, so it lies on another disk, and no backup may hold it. When a book is put back, or when one of the two files is missing, the program says so and does not start. The command `book-from-backup` below is the way on. The program refuses two files on the same disk. Only with the invented home they may lie there, so that everybody can try it.

- **What comes in is bounded.** 64 connections are open at the same time. A question has ten seconds to come in, and an answer has ten to get through. When all places are taken, the connection that has waited longest without a whole question is closed for a new one. When all of them are being answered, the new one waits for a place, for one second at most. It needs up to 160 open files for that, and two more for each reader. After its answer, a connection waits for its client to close too, for one second at most. The client of an open line has nothing more to say, so any byte from it ends the line: before the next word, and after five seconds at most when no word is due. Only a word that does not get through holds up the end, for ten seconds at most.
- **The door is asked with a `POST`** to `/api/door/v1/` and the name of the question. Its body is one JSON object with 8192 bytes at most. The head says `Content-Type: application/json` and the length of the body, and its `Origin` is our own address, so it comes from our page or our app. Everybody else gets a plain no without a reason. The log says which kind of no it was, and nothing about who has asked.
- **The server in front has to say who asks.** It writes the address of the client into the header `Cave-Address`, and it takes away each one that the client itself has sent. Of an IPv6 address only the first 64 bits count, so a whole network of one device is one address here. An address of which nobody has signed in may ask ten times at once and twice in a second after that, and all of them together 30 times at once and ten times in a second. Everybody without one right address counts as the same one. Whoever has signed in is not measured.
- **It needs a clock that was set once since the machine has started.** Only the kernel can say so, and it does while a time service such as `chrony` or `systemd-timesyncd` runs. Until then every question gets 503. After that the house needs no internet for its time. It also leaves a note, `clock-was-set`, in the folder that systemd names in `RUNTIME_DIRECTORY`, and finds it when it starts anew. In it stands the number that the kernel gives to each start of the machine, so an old note is worth nothing. It counts only when its folder follows the rule for a safe folder above, and when `RUNTIME_DIRECTORY` names one folder and not several with a colon in between. The number in it has 36 small hexadecimal signs in groups of 8, 4, 4, 4 and 12 with a hyphen in between, and at most one line end behind it; with another one no note counts and none is left. In each of these cases the house runs, and each start asks the kernel, as without `RUNTIME_DIRECTORY`. The unit needs `RuntimeDirectory=` with one folder for that. With `RuntimeDirectoryPreserve=yes` the note is still there after a stop of the unit. Without that the house is as safe, but it has to hear from the kernel again that the clock was set. The same holds with `ProcSubset=pid`, because then it cannot read that number. The unit must not have `ProtectClock=yes`: it forbids the question to the kernel, and then nobody gets an answer. Nobody has tried this under systemd yet. For its tests, a debug build takes the word `clock-is-set` behind `SETTINGS` instead.
- **No word leaves after the end.** The step that ends a session also ends the connections of its open lines. A word that was taken before and has not left yet stays in the house. What the machine has taken over before can still arrive. Each word of it was allowed at its moment, and none holds a value. This is for lines: whoever has asked while he was signed in gets the answer to that question.
- **Whoever wants it to end kills it,** at any moment. The book on the disk is always whole, and everything else is known anew after the start.
- **Its log is the standard error:** one line for the start, and at most one in a minute for each kind of trouble and for each way in which the connection of a reader ends. No name, no id and nothing from outside gets into it. When nobody reads it, 16 lines can wait, and more are lost. Nothing else waits for it. When the program cannot start or cannot go on, it says one sentence and ends with a 1, within a second and also when nobody reads it.

### A home with readers

A real home stands in a file that looks like `HOME` in `src/invented.rs`, and `home` is the whole way to it. Then two more fields have to be there:

```json
{"address": "https://home.example.com", "port": 8080, "book": "/srv/house/book.json",
 "last_book": "/srv/last/last.json", "machine": "/run/house-machine/machine",
 "home": "/srv/house/home.json", "socket": "/run/house/readers",
 "readers": [{"user": 1001, "things": ["lamp-1", "lamp-2"]}, {"user": 1002, "things": ["air-1"]}]}
```

A reader is a program of its own that asks one kind of device. It has a user of its own, who is not root, and `user` is his number. There can be 16 readers with 256 things in all, and no user and no thing stands there twice. When things of the home have no reader, the log says how many. A reader opens the socket and says what it has heard, each word in one line with 1024 bytes at most:

```json
{"word": "report", "thing": "lamp-1", "at": 5000, "holds": 60, "on": true, "brightness": 4250}
{"word": "report", "thing": "air-1", "at": 5000, "holds": 60, "temperature": 2150, "humidity": null, "co2": 600}
{"word": "doubt", "thing": "lamp-1", "at": 5000, "why": "silent"}
{"word": "here"}
```

- `at` is the moment at which it has heard that, in milliseconds of `CLOCK_BOOTTIME`, and `holds` is for how many seconds that is good. Brightness, temperature and humidity are hundredths. `why` is `silent` or `unfit`.
- **The kernel says who it is.** The socket has the rights 0660: our user and the group of its folder may open it, and nobody else, because whoever is neither our user nor in that group has no right in the folder at all, and the group cannot write there. The kernel says who it is, and whoever is no reader is closed at once. No reader can speak about a thing of another one.
- **What ends a connection:** a wrong word or a thing of somebody else, and then nothing counts that came in with it. 30 seconds without a whole word, so `here` is for a reader that has nothing to say. And a newer connection of the same reader.
- **After an end** the house does not stand behind the things of this reader, until they are heard anew. What was heard before the end does not count for that. So a reader that opens the socket waits for a second, and then it asks its device.
- **A reader that says too much** only holds up itself. The house takes 4096 bytes from it, 20 times in a second at most.
- The socket of a house that was killed is taken away at the next start, and nothing else that has its name: the look connects without waiting, and a queue that is full means that somebody is there. The folder of the socket follows the rule for a safe folder above; when it breaks the rule, the program ends at its start with `socket: permission denied.` and leaves nothing behind. The folder that systemd names in `RUNTIME_DIRECTORY` is such a place.

### What only the owner can do

These commands are for the owner at the machine itself, as the user of the program: `sudo -u house house first SETTINGS`, for example. Only that user may say them. After reading `SETTINGS`, each command first looks at the owner of the folder of `book` and refuses everybody else. Each one says what will happen, and only the word `yes` lets it go on.

- `house first SETTINGS` makes a book in which nobody is known, when there is none yet. That needs no yes. Then the program can start, and the same command shows a link for the very first person. Whoever opens it on the phone is the owner of this home. As soon as somebody is known here, there is no such link any more.
- `house owner-again SETTINGS` shows a link for the owner who has lost every key. When the new key was used once, every other key of the owner is gone, and everybody has to sign in again. For 30 days everybody who is signed in is told so.
- `house book-from-backup SETTINGS FILE` makes both files anew out of a copy of the book, while the program does not run. The people of that day are back with what they may see, and nobody has a key, because one of them may have been taken away since then. So `owner-again` comes next, and after that a look at who is known here. `FILE` may also be the book itself, which repairs a pair after an interrupted command.
- `house the-clock-is-right SETTINGS` is for a house that has once believed a time that was too late, because its time never goes back. The program must not run. The command shows the time of the machine, and after the yes everybody has to sign in again.

`house is-well SETTINGS` says whether the running house is well, and not only alive. It wants no yes and changes nothing. Root may say it too, because whoever puts a new version there is root. It shows one line and ends with a 0 when all is well. Otherwise it ends with a 1, also when nobody answers within five seconds.

```json
{"version":"0.4.1","settings":"…","clock":true,"disk":true,"readers":[{"user":1001,"here":true,"heard":3}]}
```
`settings` is the SHA-256 of the settings that this house has read when it started. `disk` is false while the last text of the book is not on the disk, and with each question the house tries once more. The house writes once when it starts and then once a minute. So a `true` means that this start could write, and a disk that goes later is noticed after a minute at most. `here` says whether the reader is connected. `heard` is how many seconds ago it has said something about one of its things, and `null` before the first time. Each reader has to be here and to be heard once. How long ago is too long is for whoever reads the line.

A link is good for ten minutes and for one new key. It stands on this screen and nowhere else: the program gets only its mark, over the socket `machine`. The kernel says who is at the other end. The user of the program may say everything, and root only `is-well`. Nobody else may even enter the folder of this socket. So it cannot be the one in `RUNTIME_DIRECTORY`, into which the readers have to get. `systemd-tmpfiles` can make it at each start of the machine.

The program and its tests have one author. Each part was written by one of two developers, and its tests in `tests/` by the other one, from the same description and without seeing the program.

`python3 -B check/whole_house.py PROGRAM` is a second reader over everything that the program says. It starts the program twice with the invented home, asks for 50 seconds as the browsers of two people do, also with 24 kinds of wrong questions, and holds every answer against the contract in `../contracts`. Whoever wrote it has not seen the program.
