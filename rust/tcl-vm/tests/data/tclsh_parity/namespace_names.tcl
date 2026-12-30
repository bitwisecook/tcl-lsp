# Names of missing namespaces, the empty name, and scripts captured already.
proc report {script} {
    puts "$script => [catch {uplevel #0 $script} m]:$m"
    puts "in n: $script => [catch {namespace eval ::n $script} m]:$m"
}
namespace eval n {
    namespace eval c {}
    variable v 1
    proc p {} {}
}
set old [catch {package require Tcl 8.5-}]
foreach script {
    {namespace exists {}}
    {namespace eval {} {namespace current}}
    {namespace parent {}} {namespace parent zz}
    {namespace children {} n} {namespace children zz}
    {namespace inscope {} {namespace current}}
    {namespace inscope zz {set a}}
    {namespace inscope zz::y {set a}}
    {namespace inscope ::zz {set a}}
    {namespace inscope c {namespace current}}
    {namespace inscope c list a b}
    {namespace eval c:: {namespace current}}
    {namespace eval x::{} {namespace current}}
} {report $script}
foreach script {
    a {namespace inscope ::x a} {::namespace inscope ::x a}
    {::namespace  inscope ::x a} {::namespace inscope} {::namespace inscope }
    {::namespace inscopex a} { ::namespace inscope ::x a} {::namespaceinscope d}
    {:namespace inscope x} {:::::namespaceinscope} "::namespace\tinscope ::x a"
} {puts [list $script [namespace eval n [list namespace code $script]]]}

namespace eval t {
    namespace eval a {proc xyz {} {}}
    namespace eval b {proc xyz {} {}}
    trace add command a::xyz delete "namespace delete ::t::b {}; #"
    trace add command b::xyz delete "namespace delete ::t::a {}; #"
}
puts [catch {namespace delete ::t} m]:$m:[namespace exists ::t]
namespace eval t {
    namespace eval a {proc xyz {} {}}
    namespace eval b {proc xyz {} {}}
    proc own {} {}
}
trace add command t::own delete {puts "own: [namespace exists ::t::b] [info commands ::t::b::*] [catch {namespace eval ::t::b {namespace current}} m]:$m";#}
trace add command t::a::xyz delete {puts "a: [namespace exists ::t] [catch {namespace delete ::t::b} m]:$m";#}
trace add command t::b::xyz delete {puts "b: [catch {namespace delete ::t::a} m]:$m";#}
puts [catch {namespace delete ::t} m]:$m:[namespace exists ::t]
namespace eval k {namespace eval l {}}
puts [catch {namespace delete k zz} m]:$m:[namespace exists k]
puts [catch {namespace delete k k::l} m]:$m
puts [catch {namespace eval n {namespace delete {}}} m]:$m:[namespace exists ::n]

if {$old} exit
report {namespace upvar {} v w; set w}
report {namespace path {{}}}
report {namespace path}
proc foo0 {} {}
foreach n {1 2} {namespace eval p$n {}; proc p${n}::foo$n {} {}}
namespace eval p3 {
    namespace path {::p1 ::p2}
    puts [lsort [info commands foo*]]
    proc foo2 {} {}
    puts [lsort [info commands foo*]]
    puts [lsort [info procs foo*]]
}
