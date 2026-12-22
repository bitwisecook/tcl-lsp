oo::class create C
proc once {} {
    oo::define C method late {} \
       {return [info frame 0]}
}
once
puts [dict get [[C new] late] line]
once
puts [dict get [[C new] late] line]
