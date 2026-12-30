proc t {b} {puts "[catch {coroutine c apply [list {} $b]} m]:$m"; catch {rename c {}}}
t {time {yield 1}}; t {interp eval {} {yield 1}}; t {lsort -command {apply {{a b} {yield 1; return 0}}} {a b}}
t {set x 1; trace add variable x read {apply {args {yield 1}}}; set x}
proc e {} {yield; error boom}; coroutine c e; catch {c}; puts $errorInfo
oo::class create C {method a {} {tailcall info level}; method d n {if {$n==0} {return ok}; my d [incr n -1]}
 method b {} {catch {tailcall puts hi}; puts after}
 method tc n {if {$n==0} {return done}; tailcall my tc [incr n -1]}
 constructor {} {}}
C create o; puts [o a]; o b; puts [o tc 2000]; puts [catch {o d 400} m]:$m
puts [catch {self} m]:$m
set i if; catch {$i {[error bad]} {}}; puts $errorInfo
set w while; catch {$w {[error bad]} {}}; puts $errorInfo
oo::class create S {constructor {} {yield in}; destructor {puts dead}}
coroutine q S create s; rename q {}; puts [info commands s]:
trace add execution o leave {apply {args {error lv}}}; catch {o a}; puts $errorInfo
