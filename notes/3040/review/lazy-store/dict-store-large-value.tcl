set payload [string repeat x 10000000]
set value [dict create nested $payload]
proc direct {} {
    global value target
    dict set target key $value
    return {}
}
proc indirect {} {
    global value target
    set command dict
    $command set target key $value
    return {}
}
puts [list direct [time direct 30]]
puts [list indirect [time indirect 30]]
