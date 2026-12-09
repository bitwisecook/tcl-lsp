proc p {c} {
    if {$c} {
        set msg x
    }
    return $msg
}
puts [p 1]
puts [p 0]
