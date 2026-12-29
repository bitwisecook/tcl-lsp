# `oo::copy` of objects and classes, and the `<cloned>` method.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s => $c:$m [expr {$c==1 ? $::errorCode : {}}]"}
oo::class create A {variable v w; constructor {} {set v 1; set w(a) 2; proc h {x {y 2}} {return $x$y}}; method m {} {return [list $v [array get w] [h 1]]}; method set x {set v $x}; destructor {puts "bye [self]"}}
A create a; oo::objdefine a {method o {} {return o[self]}; mixin -append [oo::class create ::Mx {method mx {} {return mx}}]; forward f string length; filter F; method F args {next {*}$args}; export F; unexport set}
t {oo::copy}; t {oo::copy nope}; t {oo::copy a b}; t {b m}; t {b o}; t {b mx}; t {b f abcd}; t {b set 3}; t {a m}
t {oo::copy a}; t {oo::copy a c nsc}; t {info object namespace c}; t {c m}; t {oo::copy a d nsc}; t {oo::copy a b}; t {oo::copy oo::class k}; t {oo::copy a e f g}
t {oo::copy A B}; t {B create bb}; t {bb m}; t {lsort [info class methods B]}; t {info class superclasses B}; t {info class instances B}; t {info object class B}
oo::class create S {superclass A; method <cloned> {src} {puts "cloned [self] $src"; next $src}; self method cm {} {return cm}}
S create s; t {oo::copy s s2}; t {s2 m}; t {s2 set 9}; t {s2 m}; t {s m}; t {oo::copy S S3}; t {S3 cm}; t {[S3 new] m}
oo::class create E {method <cloned> {src} {error bad}; destructor {puts Edtor}}; E create e; t {oo::copy e e2}; puts [info commands e2]; puts $::errorInfo
oo::class create N {method <cloned> {a b} {}}; N create n; t {oo::copy n n2}
namespace eval q {t {oo::copy ::a}; proc z {} {oo::copy ::a loc}; puts [z]}
t {info object call a o}; t {info object call b o}; t {info object filters b}; t {info object mixins b}
t {rename a {}}; t {b m}; t {b destroy}
