set stack {}
lappend stack 1
while {[llength $stack]} {
    set top [lindex $stack end]
    set stack [lrange $stack 0 end-1]
    if {$top < 3} {lappend stack [expr {$top + 1}]}
}
puts ok
