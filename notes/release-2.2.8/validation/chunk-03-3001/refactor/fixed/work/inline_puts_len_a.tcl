proc f {a} {
    puts [string length $a]
}
proc g {} {
    f 1
}
g
