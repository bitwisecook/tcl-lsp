proc f {a} {
    while {[info level] > 5} {}; puts done
}
proc g {} {
    f 1
}
g
