proc f {a} {
    puts [join [list [info level] 3]]
}
proc g {} {
    f 1
}
g
