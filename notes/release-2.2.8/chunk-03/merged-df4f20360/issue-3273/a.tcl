rename set S
rename append set
proc p {} {
    S n 41
    set n 5
    puts $n
}
p
