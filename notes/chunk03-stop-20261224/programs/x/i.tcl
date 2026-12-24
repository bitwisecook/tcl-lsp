proc p {} {
    foreach i {1 2} {
        set a x
        set b y
        set c z
        if {$i == 2} {return $a$b$c}
    }
}
puts [p]
set u 1
set r a
set s b
set t c
puts $r$s$t
