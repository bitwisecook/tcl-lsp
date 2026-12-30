# #3622: creating, defining and destroying classes, and their error codes.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
proc t {n s} {puts "$n [catch {uplevel #0 $s} m o]:$m [expr {[dict get $o -code]==1?[dict get $o -errorcode]:""}]"}
oo::class create A {method m {} {return m}; method p {} {}; unexport p}
oo::class create B {superclass A; method b {} {return b}}
A create z; A create y; B create x
oo::objdefine x mixin B
oo::object create o; oo::objdefine o mixin A
t 1 {info class instances A}
t 2 {info class instances B}
t 3 {info class subclasses A}
t 4 {lsort [info class methods oo::object -private]}
t 5 {lsort [info class methods oo::class -private]}
t 6 {lsort [info class methods oo::object]}
t 7 {A createWithNamespace d ::dns}
t 8 {oo::class self}
t 9 {oo::objdefine A export createWithNamespace; list [A createWithNamespace d ::dns] [info object namespace d]}
t 10 {A createWithNamespace e ::dns}
t 11 {A createWithNamespace e}
t 12 {A createWithNamespace {} q}
t 13 {A createWithNamespace e {}}
t 14 {oo::class create}
t 15 {oo::class create X {} {}}
t 16 {oo::class create {}}
t 17 {oo::class new {} {}}
t 18 {oo::define oo::object superclass A}
t 19 {oo::define A mixin A}
t 20 {oo::define A mixin B}
t 21 {oo::define A superclass B}
t 22 {oo::define A superclass z}
t 23 {oo::define A mixin z}
t 24 {oo::define A mixin nope}
t 25 {oo::define A superclass -clear x}
t 26 {oo::objdefine z class oo::class; info object isa class z}
t 27 {oo::objdefine z class A; info object isa class z}
t 28 {oo::objdefine z class z}
t 29 {oo::objdefine z class nope}
t 30 {oo::objdefine z class y}
t 33 {oo::objdefine oo::class class A}
t 34 {oo::define A definitionnamespace -bogus x}
t 35 {oo::define A definitionnamespace nosuch}
t 36 {oo::define A definitionnamespace a b c}
t 37 {oo::define oo::class definitionnamespace ::oo::define}
t 38 {oo::define A definitionnamespace ::oo::define; info class definitionnamespace A}
t 39 {oo::define A definitionnamespace {}; info class definitionnamespace A}
t 40 {oo::define A filter -remove a b; oo::define A filter a b a; info class filters A}
t 41 {oo::define A filter -remove a; info class filters A}
t 42 {oo::define A filter -clear a}
t 43 {oo::define A filter -clear; info class filters A}
t 46 {oo::class create M {superclass oo::class}; oo::define M superclass; info class superclasses M}
t 47 {oo::define A mixin -remove nope}
t 48 {oo::define A superclass -remove nope; info class superclasses A}
t 49 {oo::define A superclass -append}
t 50 {oo::define A mixin -set; info class mixins A}
t 51 {oo::class create P {superclass}}
t 52 {info class superclasses P}
t 53 {oo::define A classmethod}
t 54 {oo::define A classmethod a b}
t 55 {oo::define A initialise}
t 56 {oo::objdefine y classmethod a {} {}}
t 57 {info class instances oo::singleton}
t 58 {info object methods x -all}
t 59 {lsort [info object methods x -all -private]}
t 60 {info class methods A -all}
t 61 {lsort [info class methods A -all -private]}
