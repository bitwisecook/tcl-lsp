set ::observed {}
proc record {origin args} {lappend ::observed [linsert $args 0 $origin]}
proc finish_wait {origin message options} {
    record $origin $message [expr {[package vcompare [info tclversion] 8.6] >= 0 ? [dict get $options -code] : 1}]
    set ::finished yes
}

interp create child
interp alias child record {} record child
child eval {
    proc bgerror {message} {record default $message}
    after idle {error default_failure}
}
after idle {record root idle}
after 20
puts [list before $::observed]
update idletasks
puts [list default $::observed]

set ::observed {}
set own [after idle {record root pending}]
set other [child eval {after idle {record child pending}}]
puts [list isolated [expr {$own ne $other}] [catch {after info $other}] [catch {child eval [list after info $own]}]]
child eval {update}
puts [list child_pump $::observed]

if {[package vcompare [info tclversion] 8.5] >= 0} {
    set ::observed {}
    interp alias child finish {} finish_wait child
    interp bgerror child finish
    child eval {after idle {error waited_failure}}
    set ::finished no
    vwait ::finished
    puts [list waited $::finished $::observed]
}

if {[package vcompare [info tclversion] 8.6] >= 0} {
    set ::observed {}
    child eval {
        oo::class create Witness {destructor {error destructor_failure}}
        Witness create victim
        rename victim {}
    }
    puts [list before_destructor $::observed]
    update idletasks
    puts [list destructor $::observed]
}

set ::observed {}
child eval {after idle {record obsolete child}}
interp delete child
after idle {record root alive}
update idletasks
puts [list deleted $::observed]
