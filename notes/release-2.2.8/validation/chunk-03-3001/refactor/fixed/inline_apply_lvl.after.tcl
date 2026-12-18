proc f {a} {
    puts [apply {{} {info level}}]
}
proc g {} {
    puts [apply {{} {info level}}]
}
g
