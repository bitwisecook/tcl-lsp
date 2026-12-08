# Dynamic TclOO method and release-specific provenance

In the full fixture, a literal method retains the physical source on each measured Tcl release. Tcl 8.6 associates the dynamically substituted body with its physical defining call. Tcl 9.0 and 9.1 report a procedure frame with an absent filename and a body-local line. The standalone method always takes the mutable replacement filename, and reports a source frame for the dynamic Tcl 9 cases.

C104 covers the literal physical-source correction. The dynamic method behavior still needs a proof from existing word provenance and command-frame geometry, with a no-override control before changing behavior. Use the registry for release and method shapes.
