proc f {a} {
    puts [string cat [info level]]
}
proc g {} {
    puts [string cat [info level]]
}
g
