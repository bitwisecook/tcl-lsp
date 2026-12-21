oo::class create C
set body {return [info frame 0]}
set empty {}
oo::define {*}$empty C method \
    zero {} $body
oo::define {*}$empty C method \
    literal {} {return [info frame 0]}
oo::define C method \
    after {*}$empty {} $body
set dynamicName named
oo::define {*}$empty C method \
    $dynamicName {} $body
set object [C new]
foreach method {zero literal after named} {
    set frame [$object $method]
    puts [list $method [dict get $frame type] [dict get $frame line] [dict exists $frame file]]
}
