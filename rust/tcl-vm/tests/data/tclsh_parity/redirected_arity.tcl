# An argument-count error under aliases, ensembles, renames, tailcalls and
# coroutines, in turn and nested: each names the words its caller wrote.
proc t {l s} { set c [catch {uplevel #0 $s} m]; puts "$l: $c $m"; if {$c==1} {puts "  [lindex [split $::errorInfo \n] 0]"} }
proc p {a b} { return "$a$b" }
proc q {n} { if {$n} {q2 0} else {p 1} }
proc rec {a b} { if {$a} {return [r2]}; return x }
interp alias {} pa {} p
interp alias {} pb {} p 1
interp alias {} q2 {} q
interp alias {} r1 {} rec 1
interp alias {} r2 {} rec 0
t a1 {pa 1}
t a2 {pb}
t a3 {q2}
t a4 {q2 1}
t a5 {r1 1}
t a6 {r1}
namespace eval e { proc m {x y} {return $x$y}; proc n {} {m 1}; proc d {} {string length}; namespace export m n d; catch {namespace ensemble create} }
interp alias {} em {} e m
interp alias {} em1 {} e m 1
interp alias {} en {} e n
interp alias {} ed {} e d
t b1 {e m 1}
t b2 {em 1}
t b3 {em1}
t b4 {en}
t b5 {ed}
t b6 {em 1 2}
rename p pp
t c0 {pa 1}
interp alias {} pc {} pp
interp alias {} pd {} pc
interp alias {} pe {} pd 7
t c1 {pd 1}
t c2 {pe}
catch {namespace ensemble create -command ee -map {z {pd 5} s {string length} t pd}}
t d1 {ee z}
t d2 {ee s}
t d3 {ee t 5}
interp alias {} ez {} ee z
t d4 {ez}
proc tc {args} {tailcall {*}$args}
proc tu {args} {uplevel 1 $args}
if {[info commands tailcall] ne ""} {
foreach w {{pd 1} {pe} {ee z} {ez} {em 1} {e m 1} {string length} {pc 1 2 3}} { t tail-$w "tc $w" }
foreach w {{pd 1} {pe} {ee z} {ez} {em 1} {e m 1} {pd 1 2}} { t coro-$w "coroutine c $w" }
}
foreach w {{pd 1} {pe} {ee z} {ez} {em 1} {string length}} { t up-$w "tu $w" }
foreach w {{pd 1} {pe} {ee z} {ez}} { t ev-$w "eval {$w}" ; t if-$w "if 1 {$w}"}
