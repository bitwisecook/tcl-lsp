proc readtrace {args} {return}
proc compiled {n operand} {
    set scalar $n
    set dynamic $n
    set array(k) $n
    set traced $n
    expr {$n+1}
    trace add variable traced read readtrace
    puts [list compiled [incr scalar] [incr dynamic $operand] [incr array(k)] [incr traced]]
}
set raw 9223372036854775807
puts [list direct [incr raw]]
set read 9223372036854775807
expr {$read+1}
puts [list read [incr read]]
set cmd incr
set dynamic 9223372036854775807
expr {$dynamic+1}
puts [list dynamic [$cmd dynamic]]
set traced 9223372036854775807
expr {$traced+1}
trace add variable traced read readtrace
puts [list trace [incr traced]]
compiled 9223372036854775807 1

proc suppliedIncrement {value amount} {
    set code [catch {incr value $amount} result]
    if {$code} {
        set readingIncrement [expr {[string first "(reading increment)" $::errorInfo] >= 0}]
        return [list $code $result $readingIncrement]
    }
    return [list $code $result]
}
puts [list operands [suppliedIncrement 5 99999999999999999999] \
    [suppliedIncrement x abc] [suppliedIncrement 1.5 abc] \
    [suppliedIncrement x 2.5]]
