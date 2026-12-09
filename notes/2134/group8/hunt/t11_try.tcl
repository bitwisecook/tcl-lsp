proc p {a} {if {$a} {return 1}; return 2}
try {puts "r=[p maybe]"} on error m {puts $m}
puts [p 0]
