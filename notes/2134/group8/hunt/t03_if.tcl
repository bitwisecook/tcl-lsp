proc p {a} {if {$a} {return 1}; return 2}
if {1} {puts "r=[p maybe]"}
puts [p 0]
