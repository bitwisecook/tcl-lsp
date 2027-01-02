# A command compiled with a body that cannot be parsed is in the trace, from
# 8.5 on, and only the innermost one.
proc show script {
    set ::i 0
    catch {uplevel #0 $script}
    puts $::errorInfo
    puts --
}
set x {append ::log a; append ::log "b}
foreach body [list $x {append ::log "b}] {
    show "while 1 {$body}"
    show "for {} 1 {} {$body}"
    show "for {$body} 1 {} {}"
    show "for {} {\[incr ::i\] < 3} {$body} {}"
    show "if 1 {$body}"
    show "if 0 {} else {$body}"
    show "if 0 {} elseif 1 {$body}"
    show "switch a {a {$body}}"
    show "switch -- a a {$body} b {}"
    show "while 1 {if 1 {$body}}"
    show "if 1 {while 1 {$body}}"
    show "while 1 {eval {$body}}"
    show "proc p {} {
        while 1 {
            set y 1
            $body}
    }
    p"
}
# An error of an earlier command adds no such line.
show {while 1 {error e; append ::log "b}}
show {for {} 1 {} {error e; append ::log "b}}
# A `catch` inside a loop is in the trace of the script it evaluates.
set s [list if 1 $x]
foreach a 1 {catch $s}
puts $errorInfo
foreach a 1 {set y 1; catch $s}
puts $errorInfo
