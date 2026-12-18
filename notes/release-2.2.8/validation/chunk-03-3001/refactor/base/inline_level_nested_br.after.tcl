proc f {a} {
    puts [string length [string cat [info level] x]]
}
proc g {} {
    puts [string length [string cat [info level] x]]
}
g
