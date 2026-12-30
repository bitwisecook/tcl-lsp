oo::class create A {method m x {}}
oo::define A classmethod c {} {return cm}
puts [A c]
oo::singleton create One
puts [expr {[One new] eq [One new]}]
oo::abstract create Abs
puts [catch {Abs new} m]$m
oo::define A initialise {variable z 1}
puts [info class definitionnamespace oo::class]
oo::define A {private method p {} {}}
puts [lsort [info class methods A -scope private]]
puts [lsort [info class methods A -private]]
puts [lsort [info class methods oo::class -private]]
puts [lsort [info commands ::oo::*]]
