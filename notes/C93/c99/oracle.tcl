proc key {} {lappend ::order command; return key}
set a(key) yes
set value $a([key])
puts "direct=$value"
puts "quoted=$a([key])"
set b(key) key
puts "nested=$a($b([key]))"
set a(\[key\]) escaped
puts "escaped=$a(\[key\])"
puts "order=$order"
