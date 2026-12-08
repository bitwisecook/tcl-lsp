proc add {b c} {return [expr {$b + $c}]}
proc outer {x y} {
    puts $x
    return [add $x $y]
}
puts [outer 2 4]
