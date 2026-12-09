proc incr {args} {puts side; return 0}
proc go {} {set y 0; incr y}
go
incr z
puts done
