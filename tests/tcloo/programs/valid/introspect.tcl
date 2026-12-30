oo::class create A {method m {a {b 2}} {return $a}; forward f string length; variable v; constructor {z} {}; destructor {}}
oo::class create B {superclass A; mixin -append; filter m}
puts [info class superclasses B][info class methods A][info class definition A m][info class constructor A][info class destructor A][info class variables A][info class forward A f][info class subclasses A][info class filters B][info class mixins B][info class methodtype A m][info class call A m]
puts [info class methods A -all -private]
A create o 1
puts [info object class o][info object isa object o][info object isa class A][info object isa typeof o A][info object methods o -all][info object vars o][info object namespace o][info object isa mixin o A][info object isa metaclass A]
puts [info object class o A][info object call o m][info object variables o][info object mixins o][info object filters o]
