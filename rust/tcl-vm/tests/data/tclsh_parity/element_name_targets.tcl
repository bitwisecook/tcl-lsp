# A command that stores into the variable its argument names writes the element
# `y(c)` names, and fails where `y` is a scalar.
set path /tmp/element-parity-[expr {int(rand()*1e9)}]-[clock clicks]
set channel [open $path w]; puts $channel one\ntwo; close $channel
proc try_each {} {
    global y channel
    foreach script {
        {gets $::channel y(c)}
        {string is integer -failindex y(c) 12x}
        {catch {set q} y(c)}
        {scan 5 %d y(c)}
        {regexp a a y(c)}
        {regsub a a b y(c)}
        {dict for {y(c) v} {k 1} {}}
        {dict for {k y(c)} {k 1} {}}
        {foreach y(c) 1 {}}
        {binary scan a a y(c)}
        {lassign {1 2} y(c) z}
        {append y(c) b}
        {lappend y(c) d}
    } {
        set code [catch $script message]
        puts "$script: $code $message"
        if {[array exists y]} {puts "  [array get y]"}
    }
    puts [lsort [info vars y*]]
}
foreach first {{set y 1} {unset y; set y(b) 1}} {
    set channel [open $path]
    eval $first
    try_each
    close $channel
}
puts [lsort [info vars y*]]
file delete $path
