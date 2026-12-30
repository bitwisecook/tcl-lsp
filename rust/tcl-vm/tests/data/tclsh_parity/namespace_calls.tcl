# `info level` inside `namespace eval`, aliases across interpreters, and the
# path of a namespace being deleted.
proc foo {} {return global}
interp create c
c alias bar foo
c alias missing nosuch
interp alias {} loc {} foo
namespace eval n {
    proc foo {} {return n}
    puts [list [c eval bar] [loc] [info level 0]]
    puts [catch {c eval missing} m]:$m
}
namespace eval n puts {[info level 0]}
namespace eval n info level 0
proc w {} {namespace eval n {puts "[info level 0] [info level] [info level -1]"}}
w

if {[catch {package require Tcl 8.5-}]} exit
namespace inscope n {
    proc z {} {puts [info level 0]/[info level -1]/[info level]}
    z
}
namespace eval n {
    namespace unknown handler
    proc handler args {return "n $args"}
    puts [catch {c eval missing} m]:$m
}
namespace eval a {proc one caller {puts "a $caller"}}
namespace eval b {namespace path ::a; proc t {old new op} {one t}}
trace add command a::one delete b::t
namespace delete a
namespace eval b {puts [namespace path]:[catch {one t} m]:$m}
