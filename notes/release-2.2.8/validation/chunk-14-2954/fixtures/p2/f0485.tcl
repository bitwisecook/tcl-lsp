catch {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
format %s%s [incr i 4] \[lindex\ \$l\ 1\]
}
