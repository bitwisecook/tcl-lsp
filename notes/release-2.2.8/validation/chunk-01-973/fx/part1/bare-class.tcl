oo::class create Sample {}
rename Sample {}
puts [catch {Sample new}]
oo::class create Sample {}
puts [info object class [Sample new]]
