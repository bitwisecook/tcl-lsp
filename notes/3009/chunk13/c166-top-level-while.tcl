proc r {} {rename expr _o; proc expr args {return R}}
set i 0
while {$i < 2} {
    incr i
    if {$i == 1} {r}
    set y [expr {1+1}]
    puts y=$y
}
puts done
