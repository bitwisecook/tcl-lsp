proc f {a} {
    puts [dict create a [info level]]
}
proc g {} {
    puts [dict create a [info level]]
}
g
