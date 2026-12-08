# Standalone package forget

The fixture checks a zero-operand no-op, a repeated or unknown name, a package with both a provision and two loaders, a provided-only package, a loader-only package, unrelated packages with and without the same prefix, and re-registration.

On Tcl 8.4.20 through 8.6.18, `package f` unambiguously forgets the requested name. Tcl 9.0.5 and 9.1.0 report an ambiguous option, because those releases also expose `package files`. The next `package fo` succeeds in all five releases. The fresh native binary matches all three streams or results for each reference. The standalone binary reports a bad option for the explicit spelling in all five. Both product examples run from the package validation candidate. See the hashes and base revision.

The standalone interpreter's package storage owns removal. Grouping loader registrations by borrowed package key lets it remove an entire package in one lookup instead of adding a full-table scan for each operand. Keep the version-map's existing iteration order until C79 and C83 have their own tests. This storage choice also addresses the existing P49 scan when fetching a single package's loaders. Measure that separately.

The existing registry declares the release boundary for `files` and the availability of `forget`. Keep native and standalone release option resolution on the same definition, without rebuilding a registry or allocating a table on each package command. The Tcl 9 recording of files from a loader is a separate capability requiring its own oracle and tests. The forget implementation has yet to be tested.

All five pinned releases also agree when the selected loader forgets itself, forgets and re-registers a different version, requires an unrelated package before providing itself, forgets an exact name beside a same-prefix name, or forgets without providing. The existing runtime copies the selected loaded script before evaluation, so package removal can run safely during that script. A no-provide failure must avoid restoring the removed registration. The witness and transcripts are in the loader directory.
