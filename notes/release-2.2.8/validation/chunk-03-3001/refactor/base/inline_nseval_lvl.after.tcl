proc f {a} {
    puts [namespace eval ::ns {info level}]
}
proc g {} {
    puts [namespace eval ::ns {info level}]
}
g
