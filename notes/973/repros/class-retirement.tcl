oo::class create ::Sample {}
puts [info object isa class ::Sample]
rename ::Sample {}
puts [catch {::Sample new} result]
puts $result
oo::class create ::Sample {}
puts [info object isa class ::Sample]
