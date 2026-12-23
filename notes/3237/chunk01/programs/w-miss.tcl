rename regexp match
proc p {} {
    set n 41
    puts [match {q} abc n]
    puts $n
}
p
