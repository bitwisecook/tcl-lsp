proc p {} {
    set n 9223372036854775807
    set argv {incr n 1}
    {*}$argv
    puts $n
}
p
