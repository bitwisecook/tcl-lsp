source [file join [file dirname [info script]] lib.tcl]
[Alpha new] pong
set o [Alpha new]
try {$o ping} finally {puts f}
set o [Alpha new]
puts [info object isa typeof $o Alpha]
set o [Alpha new]
puts [info object class $o]
