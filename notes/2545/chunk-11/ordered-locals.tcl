set exterior 7
proc inspect {arg_z arg_a} {
    set local_y 1
    array set local_b {k 2}
    global exterior
    set gone 0
    unset gone
    return [list [info locals] [info locals *_?]]
}
puts [inspect 3 4]
puts [list [info locals]]
