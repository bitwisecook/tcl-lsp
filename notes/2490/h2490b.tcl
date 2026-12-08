proc pair {a b} {return <$a><$b>}
proc p {x} {pair [proc ::expr args {return hijack}] [expr {1+$x}]}
puts [p 1]
