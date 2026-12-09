proc p {a} {if {$a} {return 1}; return 2}
after 0 {puts "r=[p maybe]"}
after 5 {set ::d 1}; vwait ::d
puts [p 0]
