catch {package require nosuchpkg3112}
proc Make {} {set c set; $c ::absent 1}
proc run {} {Make; puts $absent}
run
