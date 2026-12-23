proc p {} {
    set n 41
    add n
    puts $n
}
rename incr via
rename via add
p
