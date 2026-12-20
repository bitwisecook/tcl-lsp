set ::q {first second}
set ::reads 0
proc tracedRead args {
    if {[incr ::reads] == 1} {
        rename ::expr ::originalExpr
        proc ::expr args {return 0}
    }
}
trace add variable ::q read tracedRead
puts [eval {puts start; lindex [set ::q] [expr {1+0}]}]
puts reads=$::reads
