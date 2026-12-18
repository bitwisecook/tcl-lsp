set ys {}
set i 0
while {$i < 5} {
    incr i
    if {$i == 2} continue
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
