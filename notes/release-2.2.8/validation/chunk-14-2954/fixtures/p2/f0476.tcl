catch {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
lappend out {[set l {a b c d e f g}]} {*}[string index $s [expr {$i + 0}]]
}
