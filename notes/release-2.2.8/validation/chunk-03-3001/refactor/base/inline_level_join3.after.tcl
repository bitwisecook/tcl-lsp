proc f {a} {
    puts [join [list [info level] 3]]
}
proc g {} {
    puts [join [list [info level] 3]]
}
g
