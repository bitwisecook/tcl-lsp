# Coroutines that run a method of a deleted object, and their delete traces.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
proc t s {set c [catch {uplevel #0 $s} m o]; puts "$c|$m|[expr {$c?[dict get $o -errorcode]:{}}]"}
oo::class create A {method w {} {yield; puts "back [catch {self} m] $m [namespace current] [catch {my z} m] $m"; return fin}; method z {} {return z}; destructor {puts dt}}
t {set o [A new]; coroutine co $o w}
trace add command co delete {apply {args {puts "gone $args"}}}
t {$o destroy}
t {info commands co}
t {co}
t {info commands co}
t {set o [A new]; coroutine co $o w}
trace add command co delete {apply {args {puts "gone $args"}}}
t {$o destroy}
t {rename co {}}
t {info commands co}
t {set o [A new]; coroutine co $o w}
trace add command co delete {apply {args {puts "gone $args"}}}
t {A destroy}
t {info commands co}
t {co}
proc g {} {yield 1; return 2}
coroutine co g
trace add command co delete {apply {args {puts "gone $args [info commands co] [info coroutine]"}}}
puts [co]
puts [info commands co]
proc e {} {yield 1; error x}
coroutine co e
trace add command co delete {apply {args {puts "gone $args [info commands co] [info coroutine]"; error in}}}
puts [catch {co} m]$m
proc imm {} {trace add command [info coroutine] delete {apply {args {puts "gone2 $args"}}}; return z}
puts [coroutine co imm]
