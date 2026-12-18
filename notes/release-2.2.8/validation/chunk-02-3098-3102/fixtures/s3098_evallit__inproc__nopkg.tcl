catch {package require nosuchpkg3112}
proc Make {} {eval {set ::absent 1}}
proc run {} {Make; puts $absent}
run
