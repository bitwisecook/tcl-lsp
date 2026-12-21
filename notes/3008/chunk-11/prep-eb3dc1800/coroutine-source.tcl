proc hold {body} {
    yield paused
    eval $body
}
proc runner {} {
    hold {
        set frame [info frame 0]
        list [dict get $frame type] [dict exists $frame file]
    }
}
set create coroutine
set coroutine_name c
set start runner
$create $coroutine_name $start
puts [$coroutine_name]
