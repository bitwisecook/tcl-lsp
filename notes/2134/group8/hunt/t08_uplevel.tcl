proc p {a} {if {$a} {return 1}; return 2}
uplevel #0 {puts "r=[p maybe]"}
puts [p 0]
