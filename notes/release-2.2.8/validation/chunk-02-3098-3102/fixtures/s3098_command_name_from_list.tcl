package require tcltest
proc Make {cmd args} {$cmd {*}$args}
Make set ::absent 1
puts $absent
