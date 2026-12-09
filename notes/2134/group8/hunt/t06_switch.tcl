proc p {a} {if {$a} {return 1}; return 2}
switch x {x {puts "r=[p maybe]"}}
puts [p 0]
