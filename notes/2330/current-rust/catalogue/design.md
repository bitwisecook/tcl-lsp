# Shared encoding catalogue

Tcl 8.4.20 and 8.5.19 each package 78 encoding tables. Tcl 8.6.18, 9.0.5 and 9.1.0 package 83. The pinned trees contain single-byte (`S`), double-byte (`D`), mixed-width (`M`) and escape-state (`E`) formats. The interpreters also name algorithmic Unicode encodings independent of those tables. The active product tests must check availability, aliases, byte conversions and error records for each release.

Keep the host's initial encoding fact in `tcl-platform`. Model a chosen codec in shared command core, with a release-filtered name and conversion descriptor. Both `encoding names` adapters can then enumerate the implemented entries using the same catalogue that supplies `source`, `encoding convertfrom`, `encoding convertto` and `fconfigure`. An effective interpreter encoding can change without expanding the host default enum to enumerate every codec.

Stage single-byte conversion first. Compile the canonical table data from pinned Tcl sources and keep its provenance and changes under a drift check. Reuse generated forward and reverse mappings across native and WASM. `cp1252` demonstrates why the generation needs release-specific undefined slots and profile tests. Use the C conversion error for `encoding convertfrom` and the relevant POSIX read error for `source`. Preserve the current borrowed UTF-8 and ASCII paths.

Mixed and double-byte encodings need sparse table lookups and incremental channel state. Escape-state families also need shift-state handling at channel read boundaries. Add algorithmic Unicode names independently of table generation and test their release-specific profiles. The default catalogue must advertise only working codecs. A future external Tcl encoding path would need capability and cache tests for changes to that path.

- [Pinned profile observations](profiles/)
