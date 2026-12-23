rename dict d
proc p {} {
    set n {a 41}
    puts [d set n a 5]
    puts $n
}
p
