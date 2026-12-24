proc p {} {
    set a(x) 50
    set r {}
    array for {k q} a {lappend r $k $q}
    puts $r
}
p
