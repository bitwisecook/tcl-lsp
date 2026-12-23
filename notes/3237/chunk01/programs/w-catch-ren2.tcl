rename catch grab
proc p {} {
    set n 41
    puts [grab {set n 5}]
    puts $n
}
p
