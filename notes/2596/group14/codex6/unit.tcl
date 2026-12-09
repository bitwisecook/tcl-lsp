oo::class create ::Objed {}
oo::objdefine Objed method new {} { return OBJ }
oo::class create ::Odd {}
oo::objdefine Odd method make {} {}
puts [Objed new]
puts [info object class [Odd new]]
