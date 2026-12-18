proc p {} {
    set ch [socket -async 127.0.0.1 9]
    chan event $ch writable [info coroutine]
    while {[chan configure $s -connecting]} {
        update
    }
    set s $ch
}
p
