source [file join [file dirname [info script]] lib.tcl]
puts [llength [info class methods Alpha]]
set o [Alpha new]
set ping 5
puts $ping
$o ping
go [Alpha new]
set o [Gamma new]
try {$o pong} finally {puts f}
set o [Alpha new]
$o ping; $o destroy
