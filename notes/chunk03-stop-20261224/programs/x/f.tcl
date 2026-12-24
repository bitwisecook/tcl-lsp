rename set S; proc set {a b} {return kept}
proc p {} {
    S n 41
    set n 5
    puts $n
    puts [expr {$n + 1}]
}
p
