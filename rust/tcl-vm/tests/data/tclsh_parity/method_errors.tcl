# What a method, constructor or destructor that fails or tail-calls leaves (#3512, #3530).
if {[info commands coroutine] eq ""} {
    puts "no coroutines"
    exit
}
proc say {name script} {set c [catch {uplevel #0 $script} m]; puts "$name: $c [string range $m 0 200]"; if {$c == 1} {puts "  [string range [string map [list \n |] $::errorInfo] 0 700]"}}
oo::class create C {
    constructor args {if {[lindex $args 0] eq "tail"} {tailcall error ctail}; if {[lindex $args 0] eq "bad"} {error cbad}; if {[lindex $args 0] eq "tok"} {tailcall set ::zz ctok}}
    destructor {if {[info exists ::dbad]} {error dbad}; lappend ::log dead}
    method a {} {return a[self]}
    method t1 {} {tailcall my a}
    method t2 {} {tailcall my t1}
    method t3 {} {uplevel 1 {set u 1}; tailcall [self] a}
    method loop n {if {$n == 0} {return end}; tailcall my loop [incr n -1]}
    method up {} {uplevel 1 {tailcall set ::zz uptail}}
    method evalt {} {eval {tailcall my a}}
    method catcht {} {catch {tailcall my a}; return notreached}
    method boom {} {error boom}
    method rec {} {my rec}
    method nx {} {next}
    method bad {a b} {}
    method errtail {} {tailcall my boom}
    method brk {} {break}
    method avery_long_method_name_that_goes_on_and_on_past_the_limit_of_sixty_bytes {} {error long}
}
set log {}
C create o
say t1 {o t1}
say t2 {o t2}
say t3 {o t3}
say loop {o loop 5000}
proc callup {} {set r [o up]; return never}
say up {callup}
say evalt {o evalt}
say catcht {o catcht}
say boom {o boom}
say errtail {o errtail}
say nx {o nx}
say bad {o bad 1}
say brk {o brk}
say long {o avery_long_method_name_that_goes_on_and_on_past_the_limit_of_sixty_bytes}
say ctail {C create p tail}
puts [info commands p]
say cbad {C create p bad}
puts [info commands p]
say ctok {C create p tok}
puts [info commands p]
set dbad 1
say dbad {p destroy}
puts [info commands p]
C create p
say dren {rename p {}}
unset dbad
oo::objdefine o method boom {} {next}
say nboom {o boom}
oo::objdefine o method own {} {error own}
say own {o own}
oo::objdefine o forward fr my fr
oo::objdefine o forward fe my boom
say fe {o fe}
oo::objdefine o forward fx nosuch 1
say fx {o fx}
oo::objdefine o forward fs set ::zz
say fs {o fs 9}
say nse {namespace eval ::q {error in}}
say nsp {namespace eval ::q "set x 1\nset y \"abc"}
say nsi {namespace inscope ::q {error in}}
proc nst {} {namespace eval ::q {tailcall set ::zz 5}; return after}
say nst {nst}
proc nsr {} {namespace eval ::q {return -level 2 deep}; return after}
say nsr {nsr}
say cls {oo::class create X {method m {} {error m}; error indef}}
say trace {trace add execution o {enter leave} {apply {args {puts "T [lrange $args 0 end-1] [lindex $args end]"}}}; o a}
say tracet {o t1}
say traces {rename o oo2; oo2 a}
trace add execution oo2 leave {apply {args {error traceerr}}}
say tracee {oo2 a}
say cor {coroutine cc apply {{} {C create dd bad}}}
set log {}
proc hold {} {yield; return}
say del {oo::class create L {constructor {} {yield 1; lappend ::log never}; destructor {lappend ::log ldead}}; coroutine cc L create ll; set r [info commands ll]; rename cc {}; list $r [info commands ll] $::log}
say sorted {C create cmp; oo::objdefine cmp method c {a b} {string compare $a $b}; lsort -command {cmp c} {b c a}}
say info {oo::objdefine cmp method i {} {list [info level] [info level 0] [info frame]}; expr {[llength [cmp i]]}}
say nested {C create n; oo::objdefine n method d k {if {$k} {return [my d [incr k -1]]}; info level}; n d 400}
puts $log
foreach n {o cmp n oo2 A B E S D C} {catch {rename $n {}}}
oo::class create A {constructor {} {my destroy}; destructor {lappend ::log d}}
oo::class create B {constructor {} {my destroy; error x}; destructor {lappend ::log d}}
oo::class create E {constructor {} {error x}; destructor {lappend ::log d}}
oo::class create S {superclass E; constructor {} {next}; destructor {error sd}}
say a {A new}
say b {B new}
say e {E new}
say s {S new}
oo::class create D {destructor {error dd}}
D create d
say d {d destroy}
D create d
say ren {rename d {}}
puts $log
