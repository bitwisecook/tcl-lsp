catch {package require nosuchpkg3112}
proc Make {} {set c set; $c ::absent 1}
Make
puts $absent
