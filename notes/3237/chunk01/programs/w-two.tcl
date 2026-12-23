rename regexp r1
rename r1 match
proc p {} {
    set n 41
    puts [match {b} abc n]
    puts $n
}
p
