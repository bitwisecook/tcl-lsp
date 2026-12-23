rename append i
rename list append
proc p {} {
    set n 41
    set v n
    puts [append $v 3]
    puts $n
}
p
