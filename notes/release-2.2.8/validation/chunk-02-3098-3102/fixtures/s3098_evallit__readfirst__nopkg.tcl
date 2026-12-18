catch {package require nosuchpkg3112}
proc Make {} {eval {set ::absent 1}}
puts $absent
Make
