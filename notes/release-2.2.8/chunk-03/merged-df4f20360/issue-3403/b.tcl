proc p {} {
    set k 1
    puts [array set k {a 1}]
    puts done
}
p
