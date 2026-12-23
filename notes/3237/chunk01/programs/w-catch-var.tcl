rename catch grab
proc p {} {
    set n 41
    puts [grab {error x} n]
    puts $n
}
p
