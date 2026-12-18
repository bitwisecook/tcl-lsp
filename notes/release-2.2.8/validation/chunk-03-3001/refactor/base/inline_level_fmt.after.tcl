proc f {a} {
    puts [format %d [info level]]
}
proc g {} {
    puts [format %d [info level]]
}
g
