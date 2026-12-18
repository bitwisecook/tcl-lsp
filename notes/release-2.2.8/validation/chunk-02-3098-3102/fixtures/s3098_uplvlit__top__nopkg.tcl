catch {package require nosuchpkg3112}
proc Make {} {uplevel 1 {set absent 1}}
Make
puts $absent
