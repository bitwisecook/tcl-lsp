proc p {} {
    set k 1
    puts [list [set a($k) 1] $a($k)]
}
p
