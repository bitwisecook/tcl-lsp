# A double that a character read or a list read converts reads back from
# the string it printed to (#2484), under a tcl_precision that prints digits
# that do not read back: 8.4 to 8.6 link it, 9.0 prints the shortest digits
# whatever it holds. The string a double keeps is the one it printed to first.
set one 1.0
proc reread {script} {
    set v [expr {$::one/3}]
    eval $script
    return [expr {$v*3 == 1}]/[format %.17g $v]
}
set tcl_precision 12
foreach {name script} {
    concat {set x "<$v>"}
    length {string length $v}
    index {string index $v 0}
    regsub {regsub 3 $v 3 z}
    lindex {lindex $v 0}
    foreach {foreach e $v {}}
    join {join $v}
} {
    puts "$name [reread $script]"
}
set tcl_precision 17
set w [expr {$one/3}]
string length $w
puts "printed at 17 [expr {$w*3 == 1}]"
set tcl_precision 12
set w [expr {$one/3}]
puts $w
set tcl_precision 17
string length $w
puts "printed at 12 [expr {$w*3 == 1}] $w"
set tcl_precision 12
set w [expr {$one/3}]
set u [expr {$w*3}]
set tcl_precision 17
puts "read at 12, printed at 17 $w"
string length $w
puts "[expr {$w*3 == 1}]"
