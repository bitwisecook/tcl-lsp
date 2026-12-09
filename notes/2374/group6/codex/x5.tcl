proc p {} {
    set a(k) 1
    puts [list [uplevel 0 {set a(j) 1}] $a(j)]
}
p
