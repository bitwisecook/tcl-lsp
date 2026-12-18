proc f {a} {
    puts [namespace eval ::ns {info level}]
}
proc g {} {
    f 1
}
g
