proc f {} {
    set p "again"
    set p "final"
    return $p
}
puts [f]
proc g {} {
    set q 1
    return 2
}
puts [g]
