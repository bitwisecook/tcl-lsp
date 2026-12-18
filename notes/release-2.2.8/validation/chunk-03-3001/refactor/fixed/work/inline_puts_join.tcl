proc f {a} {
    puts [join {a b} ,]
}
proc g {} {
    f 1
}
g
