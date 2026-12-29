# The reader of a Hue bridge

`hue-reader/` asks one Hue bridge for its lights, rooms, devices and connections. It cannot change them. What it has to know stands in four files in one folder. The owner puts them there, and the reader never writes them. It reads them once at the start, so start it again after a change. No file may be a link, and nobody else on the machine may change it. Nobody else may read `app.key` either: `chmod 600 app.key`.

| File | What stands in it | Where the owner gets it |
| --- | --- | --- |
| `ca.pem` | One certificate: the authority of the maker that has signed the certificate of the bridge | From the page of the maker for developers, <https://developers.meethue.com>, under "Using HTTPS". Never from the bridge: a false bridge would hand out a false one. If there are several, take the one for your kind of bridge. |
| `ca.sha256` | The SHA-256 fingerprint of this certificate, as 64 digits and small letters | `openssl x509 -in ca.pem -outform DER \| sha256sum \| cut -c1-64 > ca.sha256`. Compare it with a second source, such as an open source program for Hue bridges that brings the same certificate along. |
| `binding.json` | `{"ip": "192.168.0.2", "port": 443, "bridge_id": "ecb5fafffe000001"}` | The number has 16 characters, each 0 to 9 or a to f. It is on the label of the bridge. If the label shows only 12 of them, put `fffe` in the middle. The address is in the router, which should always give the bridge the same one. |
| `app.key` | The key for programs, in one line | From the bridge, once, after somebody has pressed its button. The page of the maker says how. |

A bridge may get a new certificate with an update. That is fine as long as the same authority has signed it for the same number. **If the maker changes the authority, the reader is blind.** It then says `NoProof` until the owner has put the new `ca.pem` and `ca.sha256` there, from the page of the maker and compared again. The reader never does this itself.

`NoProof` means that the other side is not our bridge, or could not show it. Somebody has to look: `openssl s_client -connect 192.168.0.2:443 </dev/null | openssl x509 -noout -subject -issuer -dates` shows the number, the authority and the dates. Look at the clock of the machine too. The other words name a file (`BadBinding`, `AddressNotPrivate`, `BadAuthority`, `BadKey`), the connection (`NoConnection`, `TooLate`), or what is wrong with the answer. `OldProcessor` comes at the start: the reader needs a processor from about 2014 or later (x86-64 with AVX2 and ADX), or an ARM one with AES like the one of a Raspberry Pi 5. A virtual machine has to pass these on.
