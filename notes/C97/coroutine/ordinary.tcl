info script parent
proc inside {} {
    puts [list started [info script]]
    puts [list set [info script child] [info script]]
    yield wait
    puts [list resumed [info script]]
}
puts [list returned [coroutine c inside] [info script]]
puts [list outside [info script outer]]
puts [list end [c] [info script]]
