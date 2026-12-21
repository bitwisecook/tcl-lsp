set ::q {first second}
set ::reads 0
proc tracedRead args {
    incr ::reads
    if {$::reads == 1} {
        rename ::llength ::originalLlength
        proc ::llength args {return 0}
    }
}
trace add variable ::q read tracedRead
proc p {} {lindex [set ::q] "[llength {}]"}
puts [p]
puts reads=$::reads
