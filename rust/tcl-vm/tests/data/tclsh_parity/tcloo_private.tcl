# Private methods and variables (TIP 500), and definition namespaces (TIP 524).
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t {s} { set c [catch {uplevel #0 $s} r o]; puts "$s\n   => $c [list $r] [expr {$c==1?[dict get $o -errorcode]:""}]" }
if {[package vsatisfies [info patchlevel] 8.6]} {
    puts "no private"
    exit
}
oo::class create A { private method p {} {return Ap}; method m {} {my p}; method o x {$x p}; method Un {} {}; method pub {} {} }
A create a; A create a2
t {a p}
t {a m}
t {a o a2}
t {lsort [info class methods A]}
t {lsort [info class methods A -private]}
t {lsort [info class methods A -scope private]}
t {lsort [info class methods A -scope unexported]}
t {lsort [info class methods A -scope public]}
t {lsort [info object methods a -all -private]}
t {oo::class create B {superclass A; method m2 {} {my p}; method m {} {next}}; B create b; b m}
t {b m2}
t {oo::define B method p {} {return Bp}; b m2}
t {b m}
t {b p}
t {oo::define A export p; a p}
t {b m}
t {oo::define A {private {method q {} {return q}; forward r my q; variable v w; private}}}
t {info class variables A}
t {info class variables A -private}
t {oo::define A {private variable}}
t {oo::define A {private {variable -clear}}}
t {info class variables A -private}
t {oo::objdefine a {private method z {} {return z}; method y {} {my z}}; a y}
t {a z}
t {oo::define A {private {foo bar}}}
puts $errorInfo
t {oo::define A {private self method zz {} {return 1}}; A zz}
t {oo::define A {self {private method zy {} {return 1}}}; A zy}
t {oo::define A method pp -private {} {return 1}; a pp}
t {oo::define A method pp2 -priv {} {return 1}; a pp2}
t {oo::define A renamemethod pp pq; lsort [info class methods A -scope private]}
namespace eval ::dn { proc foo {} {return "foo in [uplevel 1 namespace current]"} ; proc method args {uplevel 1 [list ::oo::define::method {*}$args]} }
t {oo::class create M {superclass oo::class; definitionnamespace -class ::dn}; M create N {foo}}
t {oo::define N foo}
t {oo::define N {method x {} {return X}}; N create n; n x}
t {oo::define N {superclass A}}
t {info class definitionnamespace M}
t {info class definitionnamespace M -instance}
t {info class definitionnamespace oo::class}
t {info class definitionnamespace oo::object -instance}
t {oo::define A definitionnamespace -instance ::dn; oo::objdefine a foo}
t {oo::define A definitionnamespace -instance {}; oo::objdefine a foo}
t {namespace delete ::dn; oo::define N method y {} {}}
t {oo::define A {variable a b a; variable}; info class variables A}
t {oo::define A {variable -set {x y} z}; info class variables A}
t {oo::define A {variable -prepend q; variable -remove z}; info class variables A}
t {oo::objdefine oo::define::filter method foo {} {return hi}; oo::define A filter foo}
