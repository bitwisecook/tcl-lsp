proc foo {} {uplevel 1 {set a(j) 2}}
proc p {} {
    set a(k) 1
    foo
    puts $a(j)
}
p
