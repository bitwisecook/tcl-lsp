proc f {a} {
    puts [string length [string cat [info level] x]]
}
proc g {} {
    f 1
}
g
