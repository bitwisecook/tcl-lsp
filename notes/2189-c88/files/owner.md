# Package file provenance

With the fixture directory as the current working directory, both pinned C Tcl 9.0.5 and 9.1.0 report `files.tcl file-provider.tcl` for a package whose loader sources the provider. After forget they return the empty list. TclVM loads the package and always returns an empty result. Standalone loads it and reports an unsupported subcommand. All command sequences exit zero after `catch`; stderr is empty.

C Tcl attributes source-file events to an active loader entry and adds its recorded package index when present. The existing package state and source execution boundary should own these events. Avoid any scans of all loaded scripts or unrelated packages. Establish nested loaders, repeated files, source errors, forget, and directly provided packages before choosing an attribution representation. The test deliberately uses a relative path from its fixture directory. The existing C97 separately tracks the missing main TclVM script path.
