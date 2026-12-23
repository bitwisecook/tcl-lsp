rename catch grab
proc p {} {
    set n 41
    puts [grab {error x; set n 5}]
    puts $n
}
p
