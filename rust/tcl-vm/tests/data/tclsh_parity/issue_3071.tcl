# #3071: `incr` error codes, wording and stack frames in each release.
set ::errorCode NONE
set n abc
puts [list [catch {incr n} m] $m $::errorCode]
proc q {} {incr a(k)}
puts [catch q m]
puts $::errorInfo
proc c {} {set n a; incr ${n}(k)}
puts [catch c m]
puts $::errorInfo
proc l {} {set n 1; incr n 08}
puts [list [catch l m] $m]
proc w {} {set n 40; incr n; incr n 3000000000; set n}
puts [w]
