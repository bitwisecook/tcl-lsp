# The commands of `oo::define` and `oo::objdefine`: their arguments, errors, frames and results.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t {s} { set c [catch {uplevel #0 $s} r o]; puts "$s\n   => $c [list $r] [expr {$c==1?[dict get $o -errorcode]:""}]" }
oo::class create C
t {oo::define}
t {oo::define C}
t {oo::define nope x}
t {oo::objdefine nope x}
t {oo::objdefine C}
proc f {} {oo::define C {return 5}; return 6}
t f
proc g {} {oo::define C {break}; return 6}
t g
proc h {} {oo::class create D {return 5}; return 6}
t h
proc h2 {} {oo::class create D2 {break}; return 6}
t h2
t {info commands D2}
t {oo::class create D3 {method}}
t {info commands D3}
t {oo::define C method}
t {oo::define C self method}
t {oo::define C self}
t {oo::define C meth x {} {}}
t {oo::define C nonesuch x {} {}}
t {oo::define C {nonesuch x}}
t {method a b c}
t {oo::define::method a b c}
t {oo::define::filter a}
t {oo::define C superclass nope}
t {oo::define C superclass C}
t {oo::define C superclass oo::object oo::object}
t {oo::define C superclass oo::class}
t {oo::define C superclass}
t {info class superclass C}
t {oo::define oo::object superclass C}
t {oo::define C mixin C}
t {oo::define C export}
t {oo::define C deletemethod}
t {oo::define C deletemethod zz}
t {oo::define C renamemethod a b}
t {oo::define C renamemethod a}
t {oo::objdefine C deletemethod}
t {oo::objdefine C {renamemethod a b c}}
t {oo::define C filter -foo}
t {oo::define C filter -clear a}
t {oo::define C variable a(1)}
t {oo::define C variable a::b}
t {oo::define C {info level}}
t {oo::define C {namespace current}}
t {oo::define C {set zork 1}}
t {info vars ::oo::define::*}
t {oo::define C {self}}
t {oo::define C {self class}}
t {oo::objdefine C {self}}
t {oo::objdefine C {self x}}
t {oo::objdefine C class C}
t {oo::objdefine C class}
t {oo::objdefine oo::object class C}
t {oo::objdefine oo::class class C}
t {oo::object new}
t {info object class oo::define::filter}
t {info object namespace oo::define::filter}
t {oo::define C filter}
t {oo::define::filter destroy}
t {oo::define C {filter -bogus x}}
t {oo::define C method x {a} -bogus {}}
t {oo::define C method x -bogus {a}  {}}
t {oo::define C constructor {}}
t {oo::define C destructor}
t {oo::define C forward x}
t {oo::define C private}
t {oo::define C definitionnamespace}
t {oo::define C definitionnamespace -class nope}
t {oo::define C definitionnamespace -foo nope}
t {oo::define oo::object definitionnamespace -class ::}
t {oo::Slot create S; S Get}
t {oo::Slot create S; S -append x}
t {oo::define C {oo::define D {}}}
t {namespace eval ::oo::define {namespace unknown}}
t {namespace eval ::oo::define {namespace path}}
t {namespace eval ::oo::define {namespace export}}
t {oo::define C {me x {} {}}}
t {oo::define C {self me x {} {}}}
t {oo::define C {se {me x {}}}}
puts $errorInfo
t {lsort [info class methods oo::Slot -private]}
t {lsort [info class methods oo::Slot]}
t {lsort [info object methods oo::define::mixin -private]}
t {oo::define C {foreach w {method export filter} {puts [namespace which $w]}}}
t {oo::define C {proc helper {} {return h}; helper}}
t {info commands ::oo::define::helper}
rename ::oo::define::helper {}
t {info commands method}
t {proc method args {return "mine: $args"}; oo::define C {method z {} {}}; method z}
