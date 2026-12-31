# A body whose last command cannot be parsed runs the commands before it.
proc show {label script} {
    set ::log {}
    set ::i 0
    set code [catch {uplevel #0 $script} message]
    puts "$label: $code <$message> <$::log>"
}
foreach {name tail} [list quote \"b bracket \[b brace \{b extra \"b\"c] {
    set body "append ::log a; append ::log $tail"
    show "$name if" [list if 1 $body]
    show "$name else" [list if 0 {} else $body]
    show "$name while" [list while {[incr ::i] < 3} $body]
    show "$name for" [list for {} {[incr ::i] < 3} {} $body]
    show "$name for-start" [list for $body {[incr ::i] < 3} {} {append ::log x}]
    show "$name for-next" [list for {} {[incr ::i] < 3} $body {append ::log x}]
    show "$name foreach" [list foreach x {1 2} $body]
    show "$name catch" [list catch $body]
    show "$name switch" [list switch a a $body]
    show "$name switch-list" [list switch a [list a $body]]
    show "$name eval" [list eval $body]
    show "$name namespace" [list namespace eval ::n $body]
    show "$name variable" "if 1 \$::body"
}

set log {}
puts [catch {if 1 {append ::log a; append ::log "b}} message]:$message:$log
set log {}
proc p {} {if 1 {append ::log a; append ::log "b}}
puts [catch {p} message]:$message:$log
set log {}
proc never {} {if 0 {append ::log "b}; return done}
puts [catch {never} message]:$message:$log
