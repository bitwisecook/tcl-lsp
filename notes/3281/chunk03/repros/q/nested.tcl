proc p {} {
    set n abc
    regsub b [string toupper $n] X n
    puts $n
}
puts [catch p r]$r
