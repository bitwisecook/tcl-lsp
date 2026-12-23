namespace eval q {}
rename incr q::plus
rename q::plus add
proc p {} {
    set n 41
    add n
    puts $n
}
p
