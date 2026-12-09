proc a {x} {
    catch "puts $x"
    foreach i $x "puts $i"
    switch $x a "puts $x"
    if 1 "puts $x"
    while 0 "puts $x"
    set r [if 1 "puts $x"]
    set q [foreach i $x "puts $i"]
    set w [uplevel 1 +$x]
    set u [eval [list puts $x]]
    set v [eval $x]
    set z [list [eval "puts $x"]]
    puts "a [eval "puts $x"] b"
    return $r$q$w$u$v$z
}
