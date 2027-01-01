# Methods called on an object while it is being taken down.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
interp bgerror {} bge; proc bge {m o} {puts "bg $m"}
proc t s {set c [catch {uplevel #0 $s} m o]; puts "$c|$m|[expr {$c?[dict get $o -errorcode]:{}}]"}
oo::class create foo {
 variable x
 method m {} {return m}
 constructor {} {
  set x 1; variable y 2
  foreach v {x y} {
  trace add variable $v unset [list apply {{self ns args} {
   puts "isa [info object isa object $self] ns [namespace exists $ns] cmd [info commands $self]"
   puts "call [catch {$self dummy} m] $m"
   puts "call [catch {$self m} m] $m"
   puts "destroy [catch {$self destroy} m] $m"
  }} [self] [self namespace]]
  }
 }
 destructor {puts dtor}
}
t {foo create a}
t {a destroy}
t {foo create b}
t {rename b {}}
t {foo create c}
t {namespace delete [info object namespace c]}
t {foo create d}
t {foo destroy}
update
oo::class create Child {
  variable p
  constructor {par} {set p $par}
  destructor {puts "child [self] [info commands $p] [catch {$p m} m] $m"; $p m}
}
oo::class create Par {
  constructor {} {Child create kid [self]; Child new [self]}
  method m {} {return m}
  destructor {puts "par"}
}
t {Par create p}
t {p destroy}
update
t {Par create p}
t {rename p {}}
update
t {Par create p}
t {Par destroy}
update
