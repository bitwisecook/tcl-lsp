proc p {} {
    set s [socket -async 127.0.0.1 9]
    chan event $s writable [info coroutine]
    while {[chan configure $s -connecting]} {
        update
    }
}
p
