proc original {} {
    rename original moved
    return [dict get [info frame 0] proc]
}
puts [list rename [original]]
proc deleted {} {
    rename deleted {}
    return [dict exists [info frame 0] proc]
}
puts [list delete [deleted]]
