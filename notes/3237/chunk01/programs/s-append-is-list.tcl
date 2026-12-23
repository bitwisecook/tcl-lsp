rename append i
rename list append
proc p {} {
    set n 41
    puts [append n 3]
    puts $n
}
p
