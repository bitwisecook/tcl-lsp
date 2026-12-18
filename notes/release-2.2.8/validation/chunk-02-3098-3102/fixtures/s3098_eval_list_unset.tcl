package require tcltest
proc Make {} {uplevel 1 {unset -nocomplain absent}}
set absent 1
Make
puts $absent
