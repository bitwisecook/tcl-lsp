proc p {} {
    set n(k) abc
    regsub b $n(k) X n(k)
    puts $n(k)
}
puts [catch p r]$r
