proc f {a} {
    eval puts \[info level\]
}
proc g {} {
    f 1
}
g
