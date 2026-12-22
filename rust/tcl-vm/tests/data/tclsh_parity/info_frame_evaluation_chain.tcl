proc chain {} {
    set out {}
    for {set level 1} {$level < [info frame]} {incr level} {
        set frame [info frame $level]
        set cmd [dict get $frame cmd]
        lappend out [string range $cmd 0 [expr {[string first " " "$cmd "] - 1}]]
    }
    return $out
}
if {[catch {info frame}]} {
    puts legacy
} else {
    proc p {} {eval {info frame}}
    puts [p]
    proc p {} {eval {info frame -1}}
    puts [dict get [p] cmd]
    proc p {} {eval {eval {chain}}}
    puts [p]
    proc p {} {if 1 {eval {set r [chain]}}; set r}
    puts [p]
    proc p {} {eval {foreach x 1 {set r [chain]}}; set r}
    puts [p]
    proc p {} {eval {if 1 {set r [chain]}}; set r}
    puts [p]
    proc p {} {eval {while 1 {set r [chain]; break}}; set r}
    puts [p]
    proc p {} {foreach x 1 {set r [chain]}; while 1 {lappend r [chain]; break}; set r}
    puts [p]
    proc p {} {catch {eval {error x}}; chain}
    puts [p]
    proc callee {} {list [dict get [info frame -1] cmd] [dict get [info frame -2] cmd]}
    proc p {} {eval {callee}}
    puts [p]
}
if {![catch {info frame}]} {
    if 1 {puts [chain]}
    while 1 {puts [chain]; break}
    switch a {a {puts [chain]}}
    eval {puts [chain]}
    eval {
        if 1 {puts [chain]}
    }
}
