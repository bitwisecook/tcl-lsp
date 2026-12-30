# Which methods a call may run, and which are listed, when a mixin, a class or
# an object exports or unexports them.
if {[info commands oo::class] eq ""} {
  puts "no TclOO"
  exit
}
oo::class create M {method m {} {return M}; unexport m}
oo::class create C {method n {} {return n}; method p {} {return p}; unexport p}
C create o
oo::objdefine o {mixin M; export m}
puts [info object call o m]; puts [catch {o m} r]$r
oo::objdefine o {unexport n}
puts [info object call o n]; puts [catch {o n} r]$r
C create o2; oo::objdefine o2 {mixin M}; puts [info object call o2 m]; puts [catch {o2 m} r]$r
oo::define M {method n {} {next}; unexport n; method p {} {next}; export p}
puts [info object call o2 n]; puts [catch {o2 n} r]$r
puts [info object call o2 p]; puts [catch {o2 p} r]$r
oo::objdefine o2 {export n; unexport p}
puts [info object call o2 n]; puts [catch {o2 n} r]$r
puts [info object call o2 p]; puts [catch {o2 p} r]$r
oo::class create N {mixin M; method m {} {next}; export m}
puts [info class call N m]; N create nn; puts [info object call nn m]; puts [catch {nn m} r]$r
oo::define N unexport m; puts [info class call N m]; oo::define M export m; puts [info class call N m];puts [info object call nn m]; puts [catch {nn m} r]$r
proc t {script} {puts "$script => [catch {uplevel #0 $script} r] $r"}
proc show o {t "$o zz"; t "$o try"; t "lsort \[info object methods $o -all]"; t "lsort \[info object methods $o -all -private]"}
oo::class create A {method a {} {}; method b {} {}; method try {} {my zz}; method Hid {} {}}
oo::class create B {superclass A; unexport a; method b {} {next}; export Hid}
oo::class create X {method a {} {return Xa}; unexport b try; method x {} {return x}; method Low {} {}; export eval}
B create p; show p; t {info class methods B -all}; t {info class methods X -all}
oo::objdefine p mixin X; show p
t {p a}; t {p b}; t {p try}; t {p Hid}; t {p eval {set q 3}}
oo::objdefine p {unexport x a; export Low; method own {} {}; method Own {} {}}; show p
t {p a}; t {p x}; t {p Low}; t {p own}; t {p Own}
oo::objdefine p {export varname nothere; unexport destroy}; show p
t {p varname v}; t {p destroy}; t {p nothere}
foreach m {a b x Low own Own eval variable varname destroy zz unknown nothere} {t "info object call p $m"; t "info class call B $m"; t "info class call X $m"}
oo::class create Q {self unexport new; unexport destroy}
t {Q new}; t {Q create q}; t {q destroy}; t {Q zz}; t {lsort [info object methods Q -all]}; t {info object call Q new}; t {info object call Q create}; t {info object call Q createWithNamespace}
oo::objdefine q export destroy; t {q destroy}
t {Q createWithNamespace a b}; oo::objdefine Q export createWithNamespace; t {Q createWithNamespace a b}; t {oo::class new}; t {oo::class zz}
oo::objdefine Q unexport destroy; t {Q destroy}; t {info object isa object Q}
oo::class create D1 {superclass A; unexport b}; oo::class create D2 {superclass A}; oo::class create D3 {superclass D1 D2}
D3 create d3; show d3; t {d3 b}; t {info object call d3 b}; t {info class call D3 b}
oo::define D3 mixin X; show d3; t {d3 a}; t {d3 b}; t {info object call d3 b}; t {info object call d3 a}
