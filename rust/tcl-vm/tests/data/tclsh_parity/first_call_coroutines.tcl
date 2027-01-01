# A first call inside a coroutine and through tailcall (8.6 on).
if {![llength [info commands coroutine]]} {
    puts "no coroutines"
    return
}
proc gen n {
    yield [info coroutine]
    for {set i 0} {$i < $n} {incr i} {yield [half $i]}
    return done
}
proc half x {expr {$x * 2}}
coroutine g gen 2
puts [list [g] [g] [g] [info commands g]]

# The body runs on with its old text after a redefinition during a yield.
proc paused {} {
    set a 1
    yield
    incr a
    return "old $a"
}
coroutine p paused
proc paused {} {return new}
puts [list [p] [paused]]

proc inner_yield {} {yield one; return two}
proc outer {} {yield; set a [inner_yield]; return "$a three"}
coroutine o outer
puts [list [o] [o]]

proc target args {list target $args [info level]}
proc jumps x {tailcall target $x; error "not reached"}
puts [jumps 1]
proc replaces {} {
    proc late {} {return "late, defined by the caller"}
    tailcall late
}
puts [replaces]
namespace eval n {
    proc target args {return "n's target"}
    proc jumps {} {tailcall target}
}
puts [n::jumps]
proc countdown n {
    if {$n == 0} {return "level [info level]"}
    tailcall countdown [expr {$n - 1}]
}
puts [countdown 100]
coroutine t apply {{} {yield; tailcall target from coroutine}}
puts [t]
proc body args {yieldto return -level 0 "to $args"; return back}
puts [list [coroutine y body a] [y]]
