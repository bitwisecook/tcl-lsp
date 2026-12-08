foreach script {
    {string insert abc 1 X}
    {dict getdef {a 1} a}
    {array set x {}; array for {k v} x {}}
    {array set y {a 1}; array default get y}
    {package files Tcl}
    {package f Nope}
    {info cmdtype set}
    {binary encode hex A}
    {string cat a b}
} {
    set code [catch $script res]
    puts [format "%-45s -> %d %s" $script $code $res]
}
