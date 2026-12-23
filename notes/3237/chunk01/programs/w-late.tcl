proc p {} {
    set n 41
    puts [match {b} abc n]
    puts $n
}
rename regexp match
p
