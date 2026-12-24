proc w {} {set ::n 5}
set n 41
if {[eval {w}]} {puts y}
puts $n
