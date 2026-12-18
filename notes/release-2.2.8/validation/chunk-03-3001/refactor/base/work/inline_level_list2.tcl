proc f {a} {
    set l [list [info level]]; puts $l
}
proc g {} {
    f 1
}
g
