# #3461: TclVM: under 8.4, `continue` in the step of a nested `for` continues the outer loop instead of failing
proc p {} {
    set r {}
    foreach o {1 2} {
        for {set i 0} {$i < 3} {incr i; continue} {lappend r $o$i}
        lappend r end
    }
    return $r
}
puts [catch p r]:$r
proc q {} {for {set i 0} {$i<3} {incr i; continue} {lappend r $i}; set r}; puts [catch q r]:$r; proc q {} {for {set i 0} {$i<3} {incr i; if {$i==2} break} {lappend r $i}; set r}; puts [catch q r]:$r
foreach o {1 2} {for {set i 0} {$i < 3} {incr i; continue} {puts $o$i}; puts end}
proc q {} {foreach o {1 2} {for {set i 0} {$i < 3} {incr i; break} {lappend r $o$i}; lappend r end}; set r}; puts [catch q r]:$r
proc q {} {set o 0; while {[incr o]<3} {for {set i 0} {$i < 3} {incr i; continue} {lappend r $o$i}; lappend r end}; set r}; puts [catch q r]:$r
