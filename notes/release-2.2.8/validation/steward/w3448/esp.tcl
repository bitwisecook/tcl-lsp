proc p {line} {return [llength [split $line \ ]]}
puts [p "a b c"]
proc q {line} {foreach w [split $line \ ] {puts <$w>}}
q "a b\\c"
puts [split "x y" \ ]
proc r {x} {return [string trimright $x \ ]|}
puts [r "ab\\ "]
proc s {x} {return [join $x \	]}
puts [s {a b}]
puts [join {a b} \ ]
