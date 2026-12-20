proc trial {} {
    try {return [list depth [info frame] current [dict get [info frame 0] type]]}
}
proc substitution {} {
    return [subst {depth [info frame] current [dict get [info frame 0] type]}]
}
puts [list try [trial]]
puts [list subst [substitution]]
