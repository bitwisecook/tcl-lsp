proc f {a} {
    foreach i 1 {puts [info level]}
}
proc g {} {
    f 1
}
g
