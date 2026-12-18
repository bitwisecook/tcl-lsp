set ys {}
set n [llength $argv]
foreach i {1 2 3} {
    if {$n == 0} {lappend ys $i} else {set ys "s$n"}
}
puts $ys
