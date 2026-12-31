proc show {label script} {
    set ::log {}; set ::i 0
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code <$m> <$::log>"
}
set n 0
foreach body [list {append ::log a"b} {append ::log a; # "open} {append ::log {"}} {append ::log \"} {append ::log a\[} \
    {append ::log "a b"} {append ::log "a;b"; append ::log c} {append ::log [append ::i "x y"]} {append ::log $::i(} \
    "append ::log a\}b" "append ::log a\\\n  b" "append ::log \}"] {
    incr n
    foreach s [list [list if 1 $body] [list foreach x {1 2} $body] [list eval $body] [list switch a [list a $body]] [list while {[incr ::i] < 3} $body]] {
        show "$n [lindex $s 0]" $s
    }
}
