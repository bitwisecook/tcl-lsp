proc show {label script} {
    set ::log {}; set ::i 0
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code <$m> <$::log>"
}
foreach {name tail} [list quote \"b bracket \[b brace \{b extra {{b}c} var \$\{b index {$a(b}] {
    set body "append ::log a; append ::log $tail"
    show "$name time" [list time $body 2]
    show "$name uplevel" [list uplevel #0 $body]
    show "$name proc" [list proc q {} $body]
    show "$name call" q
    show "$name elseif" [list if 0 {} elseif 1 $body]
    show "$name nested" [list if 1 [list if 1 $body]]
    show "$name nested-loop" [list foreach x {1 2} [list if 1 $body]]
    show "$name default" [list switch z [list a {} default $body]]
    show "$name fallthrough" [list switch a [list a - b $body]]
    show "$name not-taken" [list if 0 $body else {append ::log ok}]
    show "$name second-pass" [list for {set j 0} {$j < 2} {incr j} [list if {$j == 1} $body]]
    show "$name break" [list foreach x {1 2} "append ::log a; break; append ::log $tail"]
    show "$name first" [list if 1 "append ::log $tail"]
    if {[info tclversion] ne "8.4"} {
        show "$name apply" [list apply [list {} $body]]
        show "$name dict-for" [list dict for {k v} {a 1 b 2} $body]
    }
    if {[package vcompare [info tclversion] 8.6] >= 0} {
        show "$name try" [list try $body]
        show "$name finally" [list try {append ::log t} finally $body]
        show "$name on-error" [list try {error e} on error {} $body]
        show "$name lmap" [list lmap x {1 2} $body]
    }
}
