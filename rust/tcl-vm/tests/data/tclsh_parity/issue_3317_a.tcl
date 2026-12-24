# #3317: TclVM miscompile: `[catch {return $x} e]` stores the text `$x`
proc p {x} {
    set r [catch {return $x} e]
    puts "$r $e"
}
p 5
