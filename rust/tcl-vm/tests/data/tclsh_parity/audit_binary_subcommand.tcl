# #3014: binary encode is unknown before Tcl 8.6.
puts [catch {binary encode hex x} r]:$r
proc f {} {binary encode base64 abc; return ok}
puts [catch f r]:$r
