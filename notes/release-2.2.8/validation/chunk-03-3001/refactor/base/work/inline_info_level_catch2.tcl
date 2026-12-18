proc f {a} {
    puts [catch {info level 5} r]
}
proc g {} {
    f 1
}
g
