proc a {x} {
    eval "puts $x"
    set s [eval "puts $x"]
    set r [eval +$x]
    eval +$x
    set t [uplevel 1 "puts $x"]
    puts [catch "puts $x"]
    return $s$r$t
}
