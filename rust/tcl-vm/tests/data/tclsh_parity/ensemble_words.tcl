# The words an ensemble offers, and those its callers shortened.
if {[catch {package require Tcl 8.5-}]} exit
namespace eval ns {
    namespace export x*
    proc x1 {} {format 1}
    proc x2 {} {format 2}
    proc Unknown {ens word args} {error "no $word"}
}
foreach options {
    {-map {a x1 b x2}} {-map {a x1 b x2} -subcommands {a x1}} {-subcommands x2} {}
} {
    namespace eval ns [concat namespace ensemble create $options]
    foreach word {a b x1 x2 c} {puts "$options $word: [catch {ns $word} m]:$m"}
}
namespace eval ns {namespace ensemble create -unknown ::ns::Unknown}
puts [catch {ns spong 1} m]:$m\n$errorInfo

if {[catch {package require Tcl 8.6-}]} exit
proc target {x y} {}
namespace ensemble create -command e2 -map {s2 target}
namespace ensemble create -command e1 -map {s1 e2} -parameters foo
namespace ensemble create -command e3 -map {long {e2 s2} short {e1 s}} -parameters foo
namespace ensemble create -command e4 -map {four {e3 s}}
set s s
foreach call {
    {e1 s2 s1 a} {e1 s s1 a} {e1 $s s1 a} {e1 s2 $s a} {e1 $s $s a}
    {e3 s l} {e3 s s} {e3 1 l 2 3} {e4 f s} {e4 f l 1 2}
} {puts "$call: [catch $call m]:$m"}
interp alias {} al {} e1 s
puts [catch {al s1} m]:$m
