proc cb {args} {}
proc p {} {
set k 1
set j 2
set n 0
set l {a b}
set l2 {c d}
set s xy
set d "\x01"
set v 1
set ch [open /dev/null r+]; chan event $ch readable [list cb $ch]; while {![eof $ch]} {gets $ch x}; close $ch
}
p
