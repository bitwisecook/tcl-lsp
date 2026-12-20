proc row {label script} {
    set status [catch {uplevel 1 $script} result]
    set errorCode {}
    if {$status} {set errorCode $::errorCode}
    puts [list $label $status $result $errorCode]
}

# Before 8.6, the public C command has no private ensemble members.
puts [list qualified [lsort [info commands ::tcl::array::*]]]
set release [info tclversion]
if {[package vcompare $release 8.6] >= 0} {
    set member n
    row ambiguous-dynamic {array $member data}
    row ambiguous-literal {array n data}
}

# A procedure's literal array for must honour the same release gate as a call
# through the public ensemble. The test has one entry to avoid iteration order.
proc array_loop {} {
    array set a {k v}
    set status [catch {array for {k v} a {set pair [list $k $v]}} result]
    if {$status} {return $status}
    return [list $status $pair]
}
puts [list compiled-array-for [array_loop]]

if {[package vcompare $release 9.0] >= 0} {
    row default-set {array default s a 40}
    row qualified-get {::tcl::array::default get a}
}
