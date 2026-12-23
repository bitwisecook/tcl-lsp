rename regexp match
proc p {} {
    set n 41
    foreach x {a b} {puts [match b $x n]}
    puts $n
}
p
