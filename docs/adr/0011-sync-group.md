# ADR 0011: One module decides who is in the sync group

## Status

Accepted

## Context

Devices exchange a ledger while they hold the same group key. What happens to a device when it
joins, joins again, is put out or leaves was spread over the local-network service, the relay
service and two Kotlin view models. Each path did a part of the work, and three faults came from
the parts the others did not know about:

- a device that took the new key on the local network stayed "left out" for the cloud;
- a device that left and started a group of its own deleted the recovery copy of the old group;
- a "forgotten" device still had the key, so it kept getting the changes and came back.

There were also three ways to put a device out ("Forget", "Revoke", "Sign out" in the account),
and only one of them did what the person meant.

## Decision

- `sync/src/group.rs` owns membership: starting, entering, entering again, revoking, leaving, and
  the state that goes with them. The network service and the relay service call it and decide
  nothing themselves.
- "Revoke" is the only way to put another device out. Whoever holds the key can read the changes,
  so any action that keeps the key would only look like a removal. Both lists of devices use the
  same action: a new key and a sign-out from the cloud account. The sign-out may wait for a
  connection, the key does not.
- The new key is not sent to the remaining devices: the revoked one holds the same old key and
  could not be told apart. They join again with a pairing code.
- A device knows its own group by the fingerprints of the group's past keys. It then takes only the
  key, without the question whether to merge or replace.
- An account that already has other devices does not get a second group silently. Starting one is a
  separate choice.
- Leaving concerns only this device. It signs out of the account too, and does not touch the key or
  the recovery copy of the others.
- The app keeps the key in the secure storage of the system. The engine returns a key that changed
  and never writes it to the ledger file.

## Consequences

- After a revoke every remaining device needs a pairing code once, and a new recovery key.
- A device of an older build does not send past fingerprints. It is recognised by the marker
  signed with the old key, or as a known peer.
- Future reviews should not bring back "Forget" or a sign-out of another device that keeps the key.
