proc p {} {
    set r 1
    set r 2
    # trailing comment

}
puts [p]
proc q {} {
    set r 1
    incr r

    # c1
    # c2
}
puts [q]
