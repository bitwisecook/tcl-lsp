namespace eval ::probe {}
interp alias {} ::probe::alias {} ::upvar
set result [source [lindex $argv 0]]
puts [list result $result]
