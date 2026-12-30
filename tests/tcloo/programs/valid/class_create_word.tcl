oo::class create ::N1
oo::class create N2 {superclass ::oo::object ::N1}
puts [info class superclasses N2]
