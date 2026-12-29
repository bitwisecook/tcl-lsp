# Errors in class methods and helpers, and `oo::singleton`.
if {[package vcompare [info tclversion] 9.0] < 0} {
    puts "no TIP 478"
    exit
}
proc t {script} {
    set code [catch {uplevel #0 $script} result options]
    set errorcode [expr {$code == 1 ? [dict get $options -errorcode] : ""}]
    puts "[string trim $script]: $code|$result|$errorcode"
    if {$code == 1} {
        puts "    [string map [list \n |] $::errorInfo]"
    }
}
oo::class create C {method m args {myclass {*}$args}; method n args {my {*}$args}}
C create o
t {o m}
t {o n}
t {o m foo}
t {o n foo}
t foo
t {oo::class create E {classmethod a {} {error b}; method q {} {[self class] a}; method cv {} {classvariable x y; error z}; method li {} {link foo; foo}; method foo {} {error w}}}
t {E a}
t {[E new] q}
t {[E new] cv}
t {[E new] li}
t {oo::singleton create S {constructor {} {error noo}}}
t {S new}
t {S new}
t {S create foo}
t {S createWithNamespace foo bar}
t {oo::define S constructor args {}}
t {set s [S new]; expr {$s eq [S new]}}
t {S new 1 2}
t {$s destroy}
t {oo::copy $s}
t {info object mixins $s}
t {info object isa object $s}
oo::copy S T
t {T new}
t {expr {[T new] eq [T new]}}
t {oo::class create U {superclass S}; U new; U create x}
t {rename $s {}; expr {[S new] ne $s}}
t {oo::singleton new {method x {} {}}}
t {oo::singleton}
t {oo::singleton foo}
t {oo::objdefine E mixin; E a}
