for {set i 0} {$i < 3} {incr i} {set i 5}
puts $i
for {set j 3} {$j < 3} {incr j} {error unexpected}
puts $j
for {set a 0} {$a < 3} {incr a} {set a 100}
for {set b 0} {$b < 3} {incr b} {incr b 50}
for {set c 0} {$c < 3} {incr c} {set d [incr c 5]}
for {set e 0} {$e < 3} {incr e} {foreach e {100} {}}
proc q {} { uplevel 1 {set f 100} }
for {set f 0} {$f < 3} {incr f} {q}
puts [list $a $b $c $d $e $f]
proc maybe_break {stop} {
    for {set count 0} {$count < 3} {incr count} {
        if {$stop} break
        set count 5
    }
    return $count
}
proc maybe_continue {skip} {
    for {set count 0} {$count < 3} {incr count} {
        set count 5
        if {$skip} continue
    }
    return $count
}
puts [list [maybe_break 0] [maybe_break 1] [maybe_continue 0] [maybe_continue 1]]
