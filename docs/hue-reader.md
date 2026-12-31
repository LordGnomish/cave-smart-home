# The reader of a Hue bridge

`hue-reader/` asks one Hue bridge for its lights, rooms, devices and connections. It cannot change them. What it has to know stands in four files in one folder. The owner puts them there, and the reader never writes them. It reads them once at the start, so start it again after a change. The folder has to be closed for everybody else with `chmod 700`, and `app.key` with `chmod 600`. The folder and the files belong to the user who runs the reader, or to root. None of them may be a link, and no file may have more than 64 KiB. `Bridge::ask` hands on the bytes of the answer. It does not notice a field that stands twice in the JSON, so the program below uses an answer only after the strict reader of `decisions/` has taken it.

| File | What stands in it | Where the owner gets it |
| --- | --- | --- |
| `ca.pem` | One certificate: the authority of the maker that has signed the certificate of the bridge | From the page of the maker for developers, <https://developers.meethue.com>, under "Using HTTPS". Never from the bridge: a false bridge would hand out a false one. If there are several, take the one for your kind of bridge. |
| `ca.sha256` | The SHA-256 fingerprint of this certificate, as 64 digits and small letters | `openssl x509 -in ca.pem -outform DER \| sha256sum \| cut -c1-64 > ca.sha256`. Compare it with a second source, such as an open source program for Hue bridges that brings the same certificate along. |
| `binding.json` | Exactly these three fields: `{"ip": "192.168.0.2", "port": 443, "bridge_id": "ecb5fafffe000001"}` | The number has 16 characters, each 0 to 9 or a to f. It is on the label of the bridge. If the label shows only 12 of them, put `fffe` in the middle. The address is in the router, which should always give the bridge the same one. |
| `app.key` | The key for programs, in one line of at most 256 characters | From the bridge, once, after somebody has pressed its button. The page of the maker says how. |

A bridge may get a new certificate with an update. That is fine as long as the same authority has signed it for the same number. **If the maker changes the authority, the reader is blind.** It then says `NoProof` until the owner has put the new `ca.pem` and `ca.sha256` there, from the page of the maker and compared again. The reader never does this itself.

`NoProof` means that the other side is not our bridge, or could not show it. Somebody has to look: `openssl s_client -connect 192.168.0.2:443 </dev/null | openssl x509 -noout -subject -issuer -dates` shows the number, the authority and the dates. Look at the clock of the machine too. The other words name the folder or a file (`BadFolder`, `BadBinding`, `AddressNotPrivate`, `BadAuthority`, `BadKey`), the connection (`NoConnection`, `TooLate`), or what is wrong with the answer. `OldProcessor` comes at the start: the reader needs a processor from about 2014 or later (x86-64 with AVX2 and ADX), or an ARM one with AES like the one of a Raspberry Pi 5. A virtual machine has to pass these on.

**What the house hears about a thing.** It gets a report only if the lamp is surely one: the product data of its device name a type from the list in `hue/src/lib.rt`. A plug is `unfit`, because something that gets hot may be plugged in. Everything else is `silent`: each lamp before the devices were heard for the first time, and a lamp of another type, such as `unknown_archetype`, for ever.

## The program

`hue-reader run BRIDGE THINGS SOCKET --house-user NUMBER` asks the bridge again and again, and tells the house what its lamps say. `BRIDGE` is the folder from above. `THINGS` is a file with the list of the owner, of at most 256 things and 64 KiB: `{"things": [{"thing": "kitchen-1", "lamp": "a0000000-0000-4000-8000-000000000001"}]}`. It says which lamp at the bridge is which thing of the home. The number of a lamp is its `id` in the answer to `/clip/v2/resource/light`. The list has to be an ordinary file with one name, no link, owned by the user who runs the reader or by root, and nobody else may be able to write it. The folders on its path are not checked. `SOCKET` is the way to the socket of the house, and `NUMBER` is the user of the house, as `id -u` shows it. The reader says nothing to anybody else, and nothing if the socket belongs to somebody else.

The bridge is asked only while the house listens: for its lights every 5 seconds, for its connections every 30 seconds, and for its rooms and devices every 10 minutes. After an answer that is no good one there is a pause of 2 seconds, and it gets longer each time, up to 30 seconds. After `NoProof` it is 10 minutes. The reader then forgets every answer. If the lights had been heard, the house immediately hears that every thing is `silent`, with the moment of the last question about the lights; otherwise it hears nothing. The times when the questions are due do not change.

The last good answer about the lights counts for 15 seconds. From then on the house hears that the reader does not know the lamps any more. It hears this at that moment, even when no question to the bridge is due. When a question is on its way at that moment, the word comes when this question has ended, at most ten seconds later. Whatever happens to the reader, the house does not believe a report for longer than the 90 seconds that stand in it.

**The log is the standard error.** It gets one line for the start, and for each kind of trouble at most one in ten minutes. No address, no number of a bridge, no key, no name and no id gets into it. When the program cannot start, or when the kernel gives it no stopwatch (`CLOCK_BOOTTIME`), it says one sentence and ends with a 1. It does not wait longer than a second until somebody has taken the sentence. So a 1 without a sentence means that nobody reads the log, or that the machine gives the program no thread. If the log says again and again that the house has closed the connection, the house does not know the user of the reader, or it does not let him speak about a thing of the list. `A mistake in` names a place in the program, which has ended there.

**What a unit of systemd has to give it:**

```ini
[Service]
User=hue-reader
ExecStart=/usr/local/bin/hue-reader run /etc/hue-reader/bridge /etc/hue-reader/things.json /run/house/readers --house-user 990
Restart=always
RestartSec=30
RestrictAddressFamilies=AF_INET AF_UNIX
IPAddressDeny=any
IPAddressAllow=192.168.0.2
ProtectSystem=strict
NoNewPrivileges=yes
LimitCORE=0
```

The user needs a number that stays the same, because the house looks at it, so there is no `DynamicUser=`. It has to be allowed to write into the socket. The unit must not take away the network (`PrivateNetwork=`), `/proc`, its three threads (`TasksMax=`), or the other users (`PrivateUsers=`): with this one all of them look the same, and then the reader takes nobody for the house. The house opens its socket by itself. Behind a socket unit it would be root who listens. The program writes no file, opens no port and starts no other program, so the unit can take away much more. `LimitCORE=0` keeps the key out of a picture of its memory after a mistake. Whoever wants the program to end kills it, at any moment.
