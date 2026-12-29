# #3317: TclVM miscompile: `[catch {return $x} e]` stores the text `$x`
proc p {x} {
    if {[catch {return -code error $x} e]} {puts E:$e}
}
p boom
