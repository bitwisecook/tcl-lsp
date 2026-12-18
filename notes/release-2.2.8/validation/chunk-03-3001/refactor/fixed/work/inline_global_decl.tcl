proc f {a} {
    global gg; puts [info exists gg]
}
proc g {} {
    f 1
}
g
