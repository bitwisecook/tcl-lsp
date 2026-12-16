# min 8.5
proc a1 {} { set r 0; incr r 2 }
proc a2 {x} { set r 0; if {$x} { set r 1 } else { append r z } }
proc a3 {x} { set r 0; switch -- $x { p - q { set r PQ } default { set r D; incr r 0 } } }
proc a4 {} { set d {}; dict set d k v }
proc a5 {} { set l {1 2}; lset l 0 9 }
proc a6 {x} { set r 0; if {$x} { if {$x > 1} { set r big } else { set r small } } else { set r none } }
foreach c {a1 a2 a3 a4 a5 a6} {
    foreach arg {0 1 2 p x} {
        if {[catch {if {$c eq "a1" || $c eq "a4" || $c eq "a5"} {$c} else {$c $arg}} res]} {set res "ERR:$res"}
        puts "$c $arg -> $res"
    }
}
