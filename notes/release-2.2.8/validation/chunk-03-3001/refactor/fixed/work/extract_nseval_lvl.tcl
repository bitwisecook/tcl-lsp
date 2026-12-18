proc g {} {
    set x 1
    puts [namespace eval ::ns {info level}]
    puts $x
}
g
