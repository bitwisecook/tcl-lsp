for {set outer 0} {$outer < 3} {incr outer} {
    for {set inner 3} {$inner < 3} {incr inner} {error unexpected}
    set outer 5
}
puts $outer
