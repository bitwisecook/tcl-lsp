proc q {} {
set s [open /dev/null r+]
}
proc p {} {
set j 2
set n 0
set v x
set key a
set s0 ""
set fh [open /dev/null r]
set d {}
set l {}
set st y
proc cb {args} {}
chan event $s writable [info coroutine]
while {![eof $s]} {gets $s line}
}
p
