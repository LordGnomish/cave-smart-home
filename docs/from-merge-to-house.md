# From a merge to the running house

A new version goes through five places. In each of them somebody else looks at it, and each one can say no. Then it
ends there, and the house goes on with what runs. This way needs two people: an auditor who has looked at the version,
and the owner, who says yes at the end. Only somebody who is root at the machine itself can go past it, with `put`.

## 1. GitHub makes a version: `release.yml`

| File | Who writes it | What stops it |
| --- | --- | --- |
| `programs.tar.gz`, `programs.cdx.json` | the job `build`, out of the commit in `main` | it does not build, it needs a library that is not allowed, or a program does not start |
| `panel.tar.gz` | the workflow of `cave-portal`; `make_version.py` fetches it | no commit of its `main` has a public one, its bytes are other ones, or it was not signed there |
| `version.json` | `make_version.py`, out of `parts.json` and of what GitHub says | a check that `main` asks for is missing, not green, or not ready after an hour; its number is public already; it is night, and nothing is new |
| the trial | `on_a_machine.py`, then `together.py` with a real browser | the first person does not get in with this panel, or sees no room |
| the signatures | GitHub, for exactly this run | the owner has not set the variable `VERSIONS_GO_OUT` to `yes`; `as_at_home.py` finds what the house would refuse |
| the release `version-NUMBER` | `publish-build` | what comes back is not what was signed, or this name is taken |

## 2. The auditor says yes: `deploy/auditor/`, in a repository of his own

| File | Who writes it | What stops it |
| --- | --- | --- |
| `yes.txt` | the auditor: the number, and the checksum of the `version.json` that he has looked at | he finds something wrong |
| `newest.json`, `newest.jsonl` | `yes.py` and GitHub, after each change and every night | the public `version.json` is not the file that he has looked at |

He takes his yes back with the version of before in `yes.txt`.

## 3. The messenger brings it: `deploy/messenger/`, a small machine of its own

| File | Who writes it | What stops it |
| --- | --- | --- |
| `trust.json`, `trust.json.sig` | the owner, with a key that he uses for nothing else. He puts both there by hand | the house looks at them itself (step 4) |
| what is public | `messenger.py` fetches it every five minutes and brings it as parcels (`parcel.py`) | GitHub or the house does not answer. Then it tries again |
| `refused.json` | `messenger.py`, after a no of the house | the same version comes again only after six hours, or with another `trust.json` |

It decides nothing. Its key can say `offer`, `look` and `shows` (`by_key.py`), and nothing else.

## 4. The house looks at it and keeps it: `house_release.py offer`

Nothing of it runs yet. `offered.py` asks, `signed.py` looks who has signed it, as an ordinary user without a network,
and `version.py` judges.

| File in the house | Who writes it | What stops it |
| --- | --- | --- |
| `/opt/house/.incoming-…` | `parcel.py`, what arrives | another file, one that is too large, or ten minutes are over |
| `/var/lib/house-last/trust.json` | `offered.py` | not signed by the owner, older than the one before, or its last day is over |
| `/var/lib/house-last/newest.json` | `offered.py` | not signed by the auditor's repository (its number counts, not only its name), signed at another time than it says, or older than one before |
| `/opt/house/.waiting/` | `offered.py`: the five files of a version | not signed by our run in `main`; another archive, another panel or another machine; not the newest one; the word of the auditor is older than three days; its last day is over; its number was here; a check that `trust.json` asks for is missing |
| `counter.json`, on both disks | `kept.py`: the greatest number, what went back, the newest time | neither of them can be read. Then nothing new is taken |
| `/run/house-release/generation` | something outside of the machine, at each start | it is not the one in the counter. Then the machine was put back, and nothing new is taken before a new `trust.json` |

## 5. The owner says yes: `yes NUMBER CHECKSUM`

His key needs his finger, and it can say `yes`, `back` and `shows` (`by_key.py`). Everything of step 4 is asked once
more.

| File in the house | Who writes it | What stops it |
| --- | --- | --- |
| `/opt/house/NAME/`, with `version.json` | `house_release.py`, out of `.waiting` | a yes for another number or checksum, an archive with something else in it |
| `/opt/house/.undo` | `house_release.py`, before anything changes | the power goes off: at the next start `settle` selects the version of before |
| `counter.json` | `kept.py`. From here on this number is used up, also when the rest goes wrong | it cannot be written to both disks. Then nothing is switched |
| `now`, `before` | `house_release.py` switches, and starts both programs | they do not run or do not answer within 15 seconds, or not any more three seconds later. Then it goes back, and this number never comes again |
| `/var/lib/house-last/left.json` | `left.py`, at the end of each command | the disk cannot write. Then the version runs all the same, and the look says it |

## Afterwards: `house_look.py`, every five minutes

It compares the versions with `left.json`, the rest of the machine with `look/machine.json`, which a person has made
with `installed`, and says once what is another one, also when no word of the auditor has come for three days. It
repairs nothing. `back` goes to the version right before, when it was well here.
