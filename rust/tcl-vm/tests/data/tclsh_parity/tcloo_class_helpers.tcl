# Class methods and the helpers of method bodies (TIP 478).
if {[package vcompare [info tclversion] 9.0] < 0} {
    puts "no TIP 478"
    exit
}
proc t {script} {
    set code [catch {uplevel #0 $script} result options]
    set errorcode [expr {$code == 1 ? [dict get $options -errorcode] : ""}]
    puts "[string trim $script]: $code|$result|$errorcode"
}
t {oo::class create C {
  classmethod make {a {b 2}} {list [self] $a $b [namespace current]}
  classmethod Hid {} {return hid}
  classmethod viaself {} {my Hid}
  method m {} {list [myclass make 1] [[self class] make 3 4]}
  method h {} {myclass Hid}
}}
t {C make x}
t {C make}
t {C make 1 2 3}
t {C Hid}
t {C viaself}
t {C create o}
t {o m}
t {o make 9}
t {o h}
t {oo::class create D {superclass C; classmethod make {} {list d [next 7]}}}
t {D make}
t {D viaself}
t {D create d}
t {d m}
t {d make}
t {info class methods D -all}
t {info object methods D -all}
t {info class forward C make}
t {info class methodtype C make}
t {info class definition C make}
t {info class definition [oo::DelegateName C] make}
t {info class call C make}
t {info object call D make}
t {oo::define C {classmethod other {} {self}}}
t {D other}
t {oo::define C classmethod a}
t {oo::define C classmethod}
t {oo::define C classmethod late}
t {C late}
t {oo::objdefine o classmethod x {} {}}
t {oo::objdefine o initialise {}}
t {oo::define C initialise}
t {oo::define C initialise {variable cc 5; proc hp {} {return [namespace current]}; set r 1; info locals}}
t {oo::define C initialize {return 5}}
t {oo::define C {method cv {} {classvariable cc; incr cc}; method cv2 {} {classvariable cc dd; set dd 1; lsort [info vars]}}}
t {o cv}
t {d cv}
t {lsort [info vars [info object namespace C]::*]}
t {oo::define C {method e1 {} {classvariable}; method e2 {} {classvariable a(b)}; method e3 {} {classvariable ::a}; method e4 {} {set z 1; classvariable z}; method e5 {} {classvariable a:b; info locals}; method e6 {} {classvariable {}}; method e7 {} {classvariable a(}}}
foreach e {e1 e2 e3 e4 e5 e6 e7} {t "o $e"}
t {oo::objdefine o method e8 {} {classvariable a}}
t {o e8}
t {oo::Helpers::classvariable a}
t {oo::Helpers::classvariable}
t {oo::Helpers::callback}
t {oo::Helpers::callback a}
t {oo::Helpers::mymethod a}
t {oo::Helpers::link}
t {oo::Helpers::link a}
t {oo::define C {self method cb {} {callback x y}; method cb args {callback {*}$args}; method cb2 args {mymethod {*}$args}; method P {a args} {list $a $args [self caller]}}}
t {string map [list [info object namespace o] NS] [o cb]}
t {string map [list [info object namespace o] NS] [o cb2]}
t {string map [list [info object namespace o] NS] [o cb a {b c}]}
t {string map [list [info object namespace C] NS] [C cb]}
t {{*}[o cb P 1 2] 3}
t {{*}[o cb Nope 1 2] 3}
t {rename [info object namespace o]::my mine; o cb z}
t {{*}[o cb P 1]}
t {rename mine {}; o cb z}
t {oo::define C method l args {link {*}$args}}
t {o l foo}
t {d l {foo P} m}
t {[info object namespace d]::foo 1 2}
t {llength [[info object namespace d]::m]}
t {d l "a b c"}
t {d l "a \{b"}
t {d l {}}
t {d l {::lk P}}
t {lk 5}
t {rename [info object namespace d]::my {}; info commands lk}
t {info commands [info object namespace d]::*}
t {d destroy; C destroy; info commands ::oo::Obj*}
# What a coroutine can't be suspended in.
oo::configurable create P {property x -get {yield; return ok} -set {yield; return ok}}
t {coroutine g1 eval {[P new] configure -x 1}}
t {coroutine g2 eval {[P new] configure -x 1 -x 2}}
t {coroutine g3 eval {[P new] configure -x}}
t {coroutine g4 eval {[P new] configure}}
t {coroutine g6 oo::define P {initialise {yield 5}}}
t {coroutine g7 oo::define P {yield 5}}
t {coroutine g8 oo::class create Q {yield 5}}
t {coroutine g9 oo::singleton create S {constructor {} {yield 6}}}
t {coroutine g10 S new}
t {g10}
oo::class create R {method <cloned> x {yield 7; next $x}}
t {R create r; coroutine g12 oo::copy r r2}
t {oo::class create L {method a {} {link b; b}; method b {} {yield 8}}; coroutine g13 [L new] a}
t {oo::class create M {classmethod a {} {yield 9}}; coroutine g14 M a}
