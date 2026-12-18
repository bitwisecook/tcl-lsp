package require tcltest
set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
puts $absent
Make
