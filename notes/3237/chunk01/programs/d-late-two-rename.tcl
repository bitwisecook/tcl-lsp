proc p {} {
    set n 41
    add n
    puts $n
}
rename incr plus
rename plus add
p
