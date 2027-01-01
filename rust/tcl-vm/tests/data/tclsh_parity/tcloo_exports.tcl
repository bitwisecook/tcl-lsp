# `export` and `unexport` along the class chain, and changing the class of an object.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t {s} { set c [catch {uplevel #0 $s} r o]; puts "$s\n   => $c [list $r] [expr {$c==1?[dict get $o -errorcode]:""}]" }
oo::class create C { export Foo; method Foo {} {return 1}; unexport bar; method bar {} {return 2}}
C create c
t {c Foo}
t {c bar}
oo::class create E {superclass C; export Foo}
E create e
t {e Foo}
t {e bar}
t {e Foo}
t {oo::define E deletemethod Foo}
t {e Foo}
t {oo::class new}
t {oo::class create X {self unexport new}; X new}
t {X create}
t {X destroy x y}
t {oo::class create Y {unexport destroy; method a {} {}}; Y create y; y foo}
t {y destroy}
t {oo::define Y constructor {} { }; Y new a}
t {oo::define Y constructor {} {}; Y new a}
t {oo::define Y method a {} {next}; y a}
t {oo::objdefine y {class C}; y bar}
t {oo::objdefine y {class oo::class}; oo::define y {method z {} {return z}}; [y new] z}
t {oo::objdefine y {class C}; y new}
