proc p {line} {return [llength [split $line \ ]]}
proc s {x} {return [join $x \	]}
puts [p "a b c"]
puts [s {a b}]
