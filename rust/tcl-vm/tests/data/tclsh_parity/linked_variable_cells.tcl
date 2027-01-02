# Relative qualified names use the Tcl 8 alternate namespace path.
namespace eval ::rel {variable q rootrel; variable a; array set a {k ak}}
namespace eval ::rel::sub {variable q subq}
namespace eval ::x {proc caller {} {::rootlink}}
namespace eval ::y {namespace eval rel {}; proc caller {} {::rootlink}}
proc ::rootlink {} {upvar 1 rel::q alias; return $alias}
namespace eval ::x {proc rd {} {set rel::q}}
set out {}
proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m]"
}
row upvar-missing-child {::x::caller}
row upvar-empty-child {list [::y::caller] [info exists ::y::rel::q]}
row create-missing-child {namespace eval ::x {set rel::new N}}
row write-empty-child {namespace eval ::y {set rel::q W}; list $::rel::q [info exists ::y::rel::q]}
row create-empty-child {namespace eval ::y {set rel::fresh F}; list [info exists ::y::rel::fresh] [info exists ::rel::fresh]}
row element {namespace eval ::x {set rel::a(k)}}
row nested {namespace eval ::y {set rel::sub::q}}
row exists {list [namespace eval ::x {info exists rel::q}] [namespace eval ::y {info exists rel::q}]}
row proc-read {::x::rd}
row array {namespace eval ::x {array names rel::a}}
row upvar-zero {namespace eval ::x {upvar 0 rel::q lq; set lq}}
row unset {namespace eval ::x {unset rel::q}; info exists ::rel::q}
set out [join $out \n]
puts $out

# An upvar to the same cell fails, even if the spellings differ.
set gx G
puts F:[catch {upvar 0 gx gx} m]:$m
namespace eval ::ns {set z nsz}
puts G:[catch {namespace eval ::ns {upvar 0 z z}} m]:$m
proc ps {} {set a 1; upvar 0 a a}
puts H:[catch ps m]:$m
proc pu {} {upvar 1 gx gx}
puts K:[catch pu m]:$m
puts Q:[catch {upvar 0 gx ::gx} m]:$m
puts U:[catch {upvar 0 selfMissing selfMissing} m]:$m
puts "self-missing: [list [namespace which -variable selfMissing] [info vars selfMissing]]"
upvar #0 gx gxalias
puts L:[catch {upvar #0 gxalias gx} m]:$m
upvar 0 gxalias gxalias
puts "existing-alias: [set gxalias]"

# Trace registration creates a lookup-visible cell without declaring it.
namespace eval ::tt {}
trace add variable ::tt::traced write {apply {args {}}}
namespace eval ::tt {variable declared}
puts "listing: [lsort [info vars ::tt::*]]"
puts "exists: [info exists ::tt::traced] [info exists ::tt::declared]"
puts "trace-lookup: [list [namespace which -variable ::tt::traced]]"
trace remove variable ::tt::traced write {apply {args {}}}
puts "trace-released: [list [namespace which -variable ::tt::traced]]"
trace add variable ::tt::promoted write {apply {args {}}}
namespace eval ::tt {variable promoted}
trace remove variable ::tt::promoted write {apply {args {}}}
puts "trace-promoted: [lsort [info vars ::tt::*]]"

# Element aliases keep the original element cell across array changes.
proc show {label script} {
    set code [catch {uplevel #0 $script} res]
    puts "$label: [list $code $res]"
}
# Codex's case: element alias, then the whole array is unset.
array set a {k global}
namespace eval ::x {variable a; array set a {k local}}
upvar #0 ::x::a(k) link
unset ::x::a
show elem-read {namespace eval ::x {set a(k)}}
show elem-which {namespace which -variable ::x::a}
show elem-exists {info exists ::x::a}
# Element alias, only the element unset.
array set b {k global}
namespace eval ::x {variable b; array set b {k local}}
upvar #0 ::x::b(k) blink
unset ::x::b(k)
show elemonly-read {namespace eval ::x {set b(k)}}
show elemonly-which {namespace which -variable ::x::b}
# Scalar alias, target unset (the #2311 hold).
set c global
namespace eval ::x {variable c local}
upvar #0 ::x::c clink
unset ::x::c
show scalar-read {namespace eval ::x {set c}}
show scalar-which {namespace which -variable ::x::c}
# Element alias whose array was never created in ::x.
array set d {k global}
upvar #0 ::x::d(k) dlink
show fresh-read {namespace eval ::x {set d(k)}}
show fresh-which {namespace which -variable ::x::d}
# Element alias, array unset, then the alias written again.
array set e {k global}
namespace eval ::x {variable e; array set e {k local}}
upvar #0 ::x::e(k) elink
unset ::x::e
show rewrite-set {set elink again}
show rewrite-read {namespace eval ::x {set e(k)}}
show rewrite-global {set ::e(k)}
array set ::x::e {k replacement}
show rewrite-created {set elink again}
show replacement {set ::x::e(k)}
# Keep this alias and its target in the global namespace. Tcl 9 also
# attempts to recover the old key when reading a cross-namespace alias.
array set old_array {k old}
upvar #0 old_array(k) old_link
unset old_array
array set old_array {k replacement}
show detached-read {set old_link}
show detached-index-read {set old_link(other)}
show detached-index-write {set old_link(other) value}
puts "detached-copy: [catch {upvar 0 old_link old_link_copy} m] $m"
trace add variable old_link write list
puts "detached-traces: [list [trace info variable old_link_copy] [trace info variable old_array(k)]]"
trace remove variable old_link_copy write list
puts "detached-untraced: [list [trace info variable old_link]]"
namespace eval ::detached_owner {array set a {k value}}
upvar #0 ::detached_owner::a(k) detached_owner_link
unset ::detached_owner::a
trace add variable detached_owner_link unset list
namespace delete ::detached_owner
puts "detached-owner-traces: [list [trace info variable detached_owner_link]]"
puts "detached-invalid-traces: [list [trace info variable detached_owner_link(k)]]"
trace remove variable detached_owner_link unset list

# Unsetting an undefined element still destroys its old trace.
proc record_unset {label args} {lappend ::unset_events $label}
set unset_events {}
trace add variable pending(k) unset {record_unset direct}
show pending-unset {unset pending(k)}
puts "pending-traces: [list [trace info variable pending(k)]]"
trace add variable pending(k) unset {record_unset whole}
unset pending
upvar #0 pending_alias(k) pending_link
trace add variable pending_link unset {record_unset alias}
show pending-alias-unset {unset pending_link}
proc local_trace {} {
    trace add variable unfinished(k) unset {record_unset frame}
}
local_trace
proc rearm args {trace add variable ::pending(k) write {record_unset rearmed}}
trace add variable pending(k) unset rearm
catch {unset pending(k)}
puts "rearmed-traces: [list [trace info variable pending(k)]]"
set pending(k) new
puts "unset-events: [list $unset_events]"

# The last scalar alias release removes its undefined namespace binding.
proc check_missing {label script} {
    set status [catch {uplevel 1 $script} result]
    puts [list $label $status $result $::errorCode]
}
set released 1
unset released
check_missing removed {set released}
namespace eval ::cells {
    variable reserved
    check_missing declared {set reserved}
}
proc check_links {} {
    upvar #0 unseen target
    check_missing linked {set target}
}
check_links
check_missing held {set unseen}
