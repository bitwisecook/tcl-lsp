set ::q 1
set ::reads 0
proc tracedRead args {
    incr ::reads
    if {$::reads == 1} {
        rename ::info ::originalInfo
        proc ::info args {return rebound}
    }
}
trace add variable ::q read tracedRead
proc p {} {
    set answer [list [set ::q] [info exists whatever]]
    puts $answer
}
p
puts reads=$::reads
