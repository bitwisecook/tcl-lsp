proc p {} {
    set x 0
    unset x
    puts "[set x 1] $x"
}
p
