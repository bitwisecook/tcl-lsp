catch {package require nosuchpkg3112}
proc Make {} {uplevel 1 {set absent 1}}
proc run {} {Make; puts $absent}
run
