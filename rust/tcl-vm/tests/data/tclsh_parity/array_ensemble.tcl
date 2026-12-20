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
    row missing-exists {array default exists a}
    row missing-get {array default get a}
    row missing-unset {array default unset a}
    row default-set {array default s a 40}
    row qualified-get {::tcl::array::default get a}
    row missing-element {set a(missing)}
    row absent-element {info exists a(missing)}
    row empty-inventory {list [array get a] [array size a]}
    upvar #0 a(linked) element
    row element-alias {list [set element] [info exists element]}
    row alias-incr {incr element}

    array set a {real present}
    set search [array startsearch a]
    upvar #0 a arrayAlias
    row array-alias-set {array default set arrayAlias 50}
    row array-alias-get {array default g a}
    row default-set-keeps-search {array anymore a $search}
    row default-unset {array default u arrayAlias}
    row default-unset-keeps-search {array anymore a $search}
    array donesearch a $search
    row no-default-exists {array default exists a}
    row no-default-get {array default get a}
    row no-default-read {set a(missing)}

    proc default_reads {} {
        array default set local 40
        set read $local(read)
        append local(append) X
        lappend local(lappend) X
        incr local(incr)
        return [list $read $local(append) $local(lappend) $local(incr)]
    }
    row compiled-default-reads {default_reads}

    proc record args {lappend ::array_events [lindex $args end]}
    set array_events {}
    trace add variable a array record
    row bad-default-option {array default x a}
    row bad-default-option-traces {set array_events}
    row traced-default-get {array default get a}
    row get-traces {set array_events}

    set scalar value
    row scalar-get {array default get scalar}
    row scalar-set {array default set scalar value}
    row element-set {array default set a(k) value}
    row missing-array-element-set {array default set newArray(k) value}
    row rejected-element-storage {list [array exists newArray] [array size newArray]}
    row missing-parent {array default set noSuchNamespace::a value}

    unset a
    array set a {}
    row recreated-no-default {array default exists a}

    array default set primary one
    array default set secondary two
    upvar #0 primary selector
    proc retarget args {upvar #0 secondary ::selector}
    trace add variable primary array retarget
    row retained-get {array default get selector}
    row next-get {array default get selector}
    upvar #0 primary selector
    row live-set {array default set selector three}
    upvar #0 primary selector
    row retained-unset {array default unset selector}
    trace remove variable primary array retarget
    row after-retarget {list [array default exists primary] [array default get secondary]}

    proc remove-element {name key operation} {unset ::traced($key)}
    array default set traced fallback
    set traced(k) original
    trace add variable traced(k) read remove-element
    row retired-element-read {set traced(k)}
    row retired-element-exists {info exists traced(k)}
    set traced(k) original
    trace add variable traced(k) read remove-element
    row retired-array-get {array get traced}
}
