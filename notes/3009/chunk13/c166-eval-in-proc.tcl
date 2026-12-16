proc r {} {rename expr _o; proc expr args {return R}}
proc p {} {
    eval {
        foreach i {1 2} {
            if {$i == 1} {r}
            set y [expr {1+1}]
            puts y=$y
        }
    }
}
p
puts done
