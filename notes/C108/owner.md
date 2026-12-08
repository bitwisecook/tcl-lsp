# TclVM direct-source path representation

Pinned Tcl 8.6.18, 9.0.5 and 9.1.0 retain the actual list object given to info script. A nested command in a directly evaluating file shimmers that object to path. The setter still exposes the list initially. The getter and the original variable subsequently expose path. TclVM currently ignores the setter and reports none of those value representations. This case is independent of whether TclVM implements info frame.

The C97 draft adds filename value ownership but cannot produce path itself. TclVM has no path value representation or direct source transition for that operation. Keep this pending beyond direct filenames and Tcl object identity. Match standalone C105 through the filesystem and evaluation owners. Do not coerce source filename values at every getter.
