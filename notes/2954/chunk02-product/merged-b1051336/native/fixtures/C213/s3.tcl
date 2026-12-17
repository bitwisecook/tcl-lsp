proc p {} {
    set x 0
    unset x
    puts "[eval {set x 1}] $x"
}
p
