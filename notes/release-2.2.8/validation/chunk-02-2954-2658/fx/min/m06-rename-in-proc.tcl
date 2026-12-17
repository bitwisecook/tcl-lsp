proc p {} {
    rename set myset
    puts [list [myset x 1] $x]
}
p
