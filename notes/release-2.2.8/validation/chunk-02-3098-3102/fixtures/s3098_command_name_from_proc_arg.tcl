package require tcltest
proc Make {cmd} {$cmd}
Make {set ::absent 1}
puts $absent
