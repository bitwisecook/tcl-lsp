namespace eval n {
    interp alias {} format {} ::list
    puts [format %b 5]
}
puts [format %b 5]
