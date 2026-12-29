# #3622: classmethod, initialise, singletons and the helpers of method bodies.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
puts [lsort [info class instances oo::class]]
puts [lmap x {oo::object oo::class oo::abstract oo::configurable oo::singleton} {info object mixins $x}]
proc t {n s} {puts "$n [catch {uplevel #0 $s} m o]:$m [expr {[dict get $o -code]==1?[dict get $o -errorcode]:""}]"}
oo::singleton create One {constructor a {puts ctor-$a}; method x {} {return x}}
t 1 {expr {[One new 1] eq [One new 2]}}
t 2 {[One new] x}
t 3 {[One new] destroy}
t 4 {oo::copy [One new]}
t 5 {One create a}
t 6 {info object mixins [One new]}
t 7 {rename [One new] {}; info class instances One}
t 8 {[One new 5] x}
t 9 {info class methods oo::singleton -private}
t 10 {info class superclasses oo::singleton}
t 11 {info class superclasses oo::SingletonInstance}
t 12 {lsort [info class methods oo::SingletonInstance -private]}
t 13 {info object class One}
oo::class create A {classmethod c {x y} {list $x $y [self]}; method viaobj {} {my c 1 2}; method viaclass {} {myclass c 3 4}}
t 20 {A c 1 2}
t 21 {A create a; a c 5 6}
t 22 {a viaobj}
t 23 {a viaclass}
t 24 {oo::class create B {superclass A}; B c 7 8}
t 25 {A c}
t 26 {lsort [info class methods A -private]}
t 27 {info class call A c}
t 28 {oo::define A classmethod Priv {} {return pr}; A Priv}
t 29 {oo::define A {private classmethod pc {} {return pc}; method cpc {} {my pc}}; a cpc}
t 30 {a pc}
t 31 {oo::define A classmethod c; A c 1 2}
t 32 {oo::define oo::object classmethod zz {} {}}
t 33 {oo::define A initialise {variable z 1; proc pp {} {return pp}}; set [info object namespace A]::z}
t 34 {oo::define A method gz {} {classvariable z q; incr z; set q 1; list $z $q}; a gz; a gz}
t 35 {oo::define A method bad {} {classvariable z(1)}; a bad}
t 36 {oo::define A method bad {} {classvariable a::b}; a bad}
t 37 {oo::define A method bad {} {classvariable}; a bad}
t 38 {oo::objdefine a method bad {} {classvariable z}; a bad}
t 39 {oo::Helpers::classvariable z}
t 40 {oo::define A method cb args {callback foo {*}$args}; string map [list [info object namespace a] NS] [a cb 1 2]}
t 41 {oo::define A method cb2 args {mymethod viaobj}; eval [a cb2]}
t 42 {oo::define A method cb3 args {callback}; a cb3}
t 43 {oo::Helpers::callback x}
t 44 {oo::define A method lk {} {string map [list [namespace current] NS] [link viaobj {vv viaclass}]}; a lk}
t 45 {oo::define A method ulk {} {list [viaobj] [vv]}; a ulk}
t 46 {oo::define A method lk2 {} {link {a b c}}; a lk2}
t 47 {oo::define A method lk3 {} {link {::glk viaobj}}; a lk3; glk}
t 48 {oo::define A initialise {error foo}}
puts $errorInfo
t 49 {oo::DelegateName}
t 50 {string map [list [info object namespace A] NS] [oo::DelegateName A]}
t 51 {a destroy; info commands ::glk}
t 52 {oo::DelegateName glk}
t 53 {oo::class create D {superclass B}; oo::copy D D2; D2 c 1 2}
t 54 {expr {[oo::DelegateName D2] in [info object mixins D2]}}
t 55 {string map [list [info object namespace A] NA [info object namespace B] NB] [info class superclasses [oo::DelegateName B]]}
t 56 {A destroy; list [info commands B] [info commands D2]}
t 57 {oo::class create Q {self method m {} {return m}}; Q m}
t 58 {oo::objdefine Q mixin; oo::define Q classmethod r {} {return r}; Q r}
t 59 {namespace eval foo {oo::class create Z {classmethod new2 args {return [self]-$args}}}; foo::Z new2 1}
t 60 {oo::abstract create Abs {classmethod k {} {return k}}; list [Abs k] [catch {Abs new} m] $m}
t 61 {oo::configurable create Cf {property x; classmethod k {} {return k}}; [Cf new -x 3] configure -x}
t 62 {Cf k}
t 63 {info object isa class [oo::DelegateName Cf]}
t 64 {myclass}
t 65 {oo::class create R {method m {} {myclass}}; [R new] m}
