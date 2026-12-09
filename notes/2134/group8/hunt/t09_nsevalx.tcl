proc p {a} {if {$a} {return 1}; return 2}
namespace eval n {puts "r=[p maybe]"}
puts [p 0]
