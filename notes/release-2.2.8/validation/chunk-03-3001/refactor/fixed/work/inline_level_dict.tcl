proc f {a} {
    puts [dict create a [info level]]
}
proc g {} {
    f 1
}
g
