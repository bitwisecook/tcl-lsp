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

foreach s [list [open /dev/null r+]] {
chan event $s writable [namespace code {cb}]
for {} {![eof $s]} {} {gets $s line}
}
close $s
}
p
