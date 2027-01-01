# Issue 3778: `vwait` returns after any write or unset of its global variable,
# whatever value it had before.
proc in {item list} {expr {[lsearch -exact $list $item] >= 0}}
proc wait {name script} {
    set late [after 5000 {puts "late event ran"}]
    after 1 $script
    set code [catch {vwait $name} message]
    puts "$name: $code <$message> early=[in $late [after info]]"
    after cancel $late
}
set done 1
wait done {set done 1}
wait ::done {set ::done 1}
wait fresh {set fresh {}}
wait fresh {set fresh {}}
wait done {unset done}
wait done {set done 2; unset done}
puts [info exists done]
array set a {k 1 j 2}
wait a(k) {set a(j) 2; set a(k) 1}
wait a {set a(j) 2}
wait a(k) {unset a}
wait a(new) {set a(new) 1}
puts [lsort [array names a]]

# Written through other names, linked before and during the wait.
proc linked {} {
    upvar #0 done other a(new) element
    wait done [list [namespace which -command write] other]
    wait done {upvar 0 done top; set top 1}
    wait done {append done {}}
    wait done {incr done 0}
    wait done {lappend done x}
}
proc write {name} {upvar #0 done d; set d 1}
linked
namespace eval n {
    variable v 1
    proc set_v {} {variable v; set v 1}
}
wait n::v n::set_v
wait n::v {namespace delete n}

# The name is global, also in a procedure with a local of that name.
proc local {} {
    set done here
    wait done {set done 1}
    set done
}
puts [local]
proc declared {} {
    global done
    wait done {set done 1}
}
declared

# Nothing of the wait shows afterwards, or to `trace info` meanwhile.
wait done {set seen [trace info variable done]; set done 1}
puts <$seen><[trace info variable done]>
wait never {set ::other 1; after 1 {set never 1}}
unset never
puts [info vars never]

# One wait within another.
wait done {wait inner {set inner 1}; set done 1}
proc note {args} {puts "trace $args"}
trace add variable done write note
wait done {set done 1}

foreach name {none::x done(k) a} {
    puts [catch {after 1 {set a(k) 1}; vwait $name} message]:$message
}

# A link that only a suspended coroutine has, or an element's.
if {[llength [info commands coroutine]]} {
    proc writer {target} {upvar #0 $target w; yield; set w 1}
    foreach target {done a(k)} {
        coroutine resume writer $target
        wait $target resume
    }
    # Only 9.0 and later run an array's traces for a link to an element.
    if {[package vcompare [info tclversion] 9.0] >= 0} {
        coroutine resume writer a(k)
        wait a resume
    }
}
