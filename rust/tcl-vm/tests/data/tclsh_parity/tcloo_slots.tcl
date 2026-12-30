# The slot operations of `superclass`, `mixin`, `filter` and `variable`.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
foreach c {A B C D} {oo::class create $c}
oo::class create E {superclass A}; 
proc sh {} {puts "[info class superclasses E]/[info class mixins E]/[info class filters E]/[info class variables E]"}
foreach s {superclass mixin filter variable} v {{A B C} {B C D} {f g f} {x y x}} {
 foreach op {{} -append -set -clear -prepend -remove -appendifnew -foo -} {
  t "oo::define E $s $op $v"; sh
  t "oo::define E $s $op [lindex $v 1]"; sh
 }
 t "oo::define E $s -set"; sh; t "oo::define E $s"; sh; t "oo::define E $s -clear x"; sh; t "oo::define E $s nope"; sh; t "oo::define E $s E"; sh; t "oo::define E $s -remove nope"; sh
}
t {oo::define E superclass oo::object}; sh; t {oo::define A superclass E}; t {oo::define E mixin E}; t {oo::define A superclass}; t {info class superclasses A}; t {info class superclasses oo::object}
E create o; t {oo::objdefine o mixin A}; t {oo::objdefine o mixin -append B}; t {info object mixins o}; t {oo::objdefine o mixin}; t {info object mixins o}; t {oo::objdefine o variable a -b}; t {oo::objdefine o variable a::b a(1)}; t {info object variables o}; t {oo::objdefine o superclass A}; t {oo::objdefine o mixin A A}
t {oo::define oo::object superclass A}; t {oo::define oo::class superclass A}; t {oo::define E superclass A A}
