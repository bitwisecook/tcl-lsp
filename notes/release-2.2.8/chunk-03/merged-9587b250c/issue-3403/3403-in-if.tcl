proc p {} {
    set k 1
    if {[array set k {a 1}] eq ""} {puts done}
}
p
