package require tcltest
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
if {[llength $::argv] > 5} {Make}
puts $absent
