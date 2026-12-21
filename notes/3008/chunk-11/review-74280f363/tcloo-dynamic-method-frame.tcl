if {[llength [info commands ::oo::class]] == 0} {puts legacy; return}
oo::class create C
set body {return [info frame 0]}
oo::define C method inlineDynamic {} $body
oo::define C {
    method blockDynamic {} $::body
    method blockLiteral {
    } {return [info frame 0]}
}
oo::define C method inlineLiteral {
} {return [info frame 0]}
C create o
foreach method {inlineDynamic blockDynamic blockLiteral inlineLiteral} {
    set f [o $method]
    puts [list $method [dict get $f type] [dict get $f line] [dict exists $f file]]
}
