# Standalone info script loses the filename value representation

Run the same input through stdin under each Tcl release. The pinned Tcl 8.6.18, 9.0.5 and 9.1.0 executions keep the list value held by `info script`. The standalone runtime exposes a fresh string value for the same characters. Both products exit zero with no stderr. The pinned Tcl file-mode unsupported representation reports a pure string on this fixture, so the reproduction is scoped to stdin.

The runtime copies the Tcl object's bytes into its script stack on the setter, and copies those bytes back into a new object for the getter. An owned interpreter-local Tcl object can preserve the representation. Source-frame provenance and error paths still need the actual source path from the active file boundary. Review `current_source_file` separately, since it currently takes provenance from the same stack and clones bytes into an Rc. Match C Tcl's reference count ownership and child interpreter isolation. Reuse the existing standalone object retention API.

The standalone ownership wrapper is `crate::expr::Owned`. The setter can retain its input and the getter can use `set_result` on the existing live object. Save the prior owned value for each file activation without keeping a borrow across evaluation. Move it outside coroutine flow swapping so caller and coroutine share it. C Tcl keeps child interpreters separate.

The TclOO literal method path also reads the mutable name through `current_source_file`. Pinned Tcl preserves the physical filename for a literal method defined in a file and leaves the filename absent for a stdin-defined literal method. The standalone runtime instead attaches the mutable override in both. Use the existing command-frame or argument-location owner for the physical source. C105 tracks immediate frame display separately. C107 tracks dynamic method provenance separately.

The staged ownership and combined test-first patches apply cleanly. The candidate has no Cargo results and needs C105's path value and direct frame transition before shipping. See the draft directory. C108 records the analogous missing native value representation.
