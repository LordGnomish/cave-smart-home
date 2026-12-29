# house

It reads the owner's description through the bounded `decisions::json` reader and checks it.
It keeps the last usable report and the current doubt for each thing.
It writes the values and names answers of the cave-home-2 contract.
Numbers are written exactly, without floating-point conversion.
Room filtering is supplied by the caller through `may_see`.

It does not read files, access a network or clock, or write logs.
It does not handle HTTP, sessions, permissions, devices, or open lines.
It does not decide when a device should be asked for another report.
