# tcl-bigip-schema

BIG-IP configuration kinds, property descriptors, reference edges, shipped
base identities and versioned profile defaults. The data is independent of
the Tcl command registry. `tcl-bigip` exposes it to generic tooling through
its `schema` module. Object snapshots are JSON values; presentation and
canonical escaping belong to the caller's snapshot serializer.

The embedded base identities, field defaults and profile defaults preserve the
historical repository tables. The base tables are labelled 17.1 and the profile
table retains its recorded version bounds. The owner set live extraction
and verification to BIG-IP 21.1 and will handle the private capture and
manifest separately.

The three snapshots carry counted rows. Counts and UTF-8 byte lengths are
little-endian unsigned 32-bit values. Each string carries its byte length and
its original UTF-8 bytes.

- `base-object-names.data` holds triples of module, object type and name.
- `base-objects.data` adds a counted list of field/value pairs to each triple.
- `profile-defaults.data` holds a profile name, its tmsh kind and a counted
  list of fields. Each field holds a name, value and lower/upper version bound.
  A zero byte marks an absent bound. A one byte precedes four little-endian
  unsigned 16-bit components for a present bound.

The decoder reads each snapshot once. String views borrow the embedded bytes
for the lifetime of the program, and the typed lookups retain file order.

With access to a private SCF capture, export an exact BIG-IP release with
`cargo xtask import-profile-defaults /private/capture.scf --version
21.1.0.1 --output /private/profile-defaults.data`. Repeating the command with
`--check` compares a fresh export to that output. The importer takes the
root `ltm profile` of each type and records its field values from the supplied
build onward. Review version bands across captures before replacing any
historical default table.
