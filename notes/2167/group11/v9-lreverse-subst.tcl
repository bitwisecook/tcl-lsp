proc add {b c} {return [expr {$b + $c}]}
proc outer {} {
    set x 2
    set y 4
    set t [lreverse {a b}]
    return [add $x $y]
}
outer
