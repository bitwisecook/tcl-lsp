proc p {opt} {
    if {$opt eq "m"} { set multi(m) 1 }
    set r(m) 1
    while {[set err [string length $opt]]} {
        if {[info exists r($opt)] && [info exists multi($opt)]} { return yes }
        return no
    }
}
puts [p m]
