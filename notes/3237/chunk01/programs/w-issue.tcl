rename regexp match
proc p {} {
    set n 41
    puts [match {b} abc n]
    puts $n
}
p
