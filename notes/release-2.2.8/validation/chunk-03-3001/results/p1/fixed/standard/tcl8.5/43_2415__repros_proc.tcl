puts "FXMARK 43_2415__repros_proc"
proc bump {name {by 1}} {upvar 1 $name v; incr v $by}
proc p {} {
    set m 1
    if {[bump m] == 2} {puts yes} else {puts no}
    puts $m
}
p
