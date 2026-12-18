package require tcltest
proc Make {} {uplevel 1 {set absent 1}; return v}
puts [Make]$absent
