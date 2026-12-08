proc p {a} {if {$a} {return 1}; return 2}
puts [p 0]
puts [p maybe]
