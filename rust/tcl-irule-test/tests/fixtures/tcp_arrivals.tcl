# STATE-8: BIG-IP VE 21.1.0.1 build 0.0.26, TCP-only staged arrivals and orderly closes.
proc assert_eq {actual expected label} {
    if {$actual ne $expected} { error "$label: expected <$expected>, got <$actual>" }
}
::orch::init -tmos_version 21.1.0.1
::orch::configure -profiles {TCP}

proc reset_case {} {
    ::orch::reset
    set ::trace {}
    ::orch::load_irule {
        when CLIENT_ACCEPTED {
            lappend ::trace [list accepted [expr {[::orch::backend_connection_id] != 0}]]
            if {$::side eq "client"} { TCP::collect 4 }
        }
        when SERVER_CONNECTED {
            lappend ::trace [list connected [expr {[::orch::backend_connection_id] != 0}]]
            if {$::side eq "server"} { TCP::collect 4 }
        }
        when SERVER_CLOSED {
            lappend ::trace [list server_closed [expr {[::orch::backend_connection_id] != 0}]]
        }
        when CLIENT_CLOSED {
            lappend ::trace [list closed [expr {[::orch::backend_connection_id] != 0}]]
        }
    }
}

set ::side none
reset_case
::orch::start_tcp_replay
assert_eq $::trace {{accepted 0} {connected 1}} C0-attachment
assert_eq [::orch::receive_tcp_chunk client ab] ab C0-first-forward
assert_eq [::orch::receive_tcp_chunk client cd] cd C0-second-forward
assert_eq $::trace {{accepted 0} {connected 1}} C0-events
assert_eq [lsearch -exact [::itest::get_fired_events] CLIENT_DATA] -1 C0-no-data-event
::orch::finish_tcp_replay client
assert_eq [lrange $::trace 2 end] {{closed 1} {server_closed 1}} C0-client-fin-order-and-live-state
assert_eq [::orch::backend_connection_id] 0 C0-client-fin-reset

reset_case
::orch::start_tcp_replay
assert_eq $::trace {{accepted 0} {connected 1}} C0S-attachment
::orch::finish_tcp_replay server
assert_eq [lrange $::trace 2 end] {{server_closed 1} {closed 1}} C0S-server-fin-order-and-live-state
assert_eq [::orch::backend_connection_id] 0 C0S-server-fin-reset

set ::side client
foreach ::release {1 0} case {C1 C2} {
    reset_case
    ::orch::load_irule {
        when CLIENT_DATA {
            lappend ::trace [list client [::orch::backend_connection_id] [TCP::payload] [TCP::payload length]]
            lappend ::trace [list scoped [clientside {TCP::payload}] \
                [catch {serverside {TCP::payload}} server_read] $server_read]
            if {$::release} { lappend ::trace [list release [TCP::release] [TCP::payload length]] }
        }
    }
    ::orch::start_tcp_replay
    assert_eq [::orch::receive_tcp_chunk client ab] {} $case-first-hold
    assert_eq $::trace {{accepted 0}} $case-held-events
    assert_eq [::orch::backend_connection_id] 0 $case-held-attachment
    assert_eq [::orch::receive_tcp_chunk client cd] abcd $case-forward
    set expected {{accepted 0} {client 0 abcd 4} {scoped abcd 1 {command serverside error:server side connection does not exist. (line 1)}}}
    if {$::release} { lappend expected {release 4 0} }
    lappend expected {connected 1}
    assert_eq $::trace $expected $case-order
    assert_eq $::state::connection::client_payload {} $case-clear
    ::orch::finish_tcp_replay
}

reset_case
::orch::load_irule {
    when CLIENT_DATA {
        lappend ::trace [list client [::orch::backend_connection_id] [TCP::payload] [TCP::payload length]]
    }
}
::orch::start_tcp_replay
assert_eq [::orch::receive_tcp_chunk client ab] {} C3-first-hold
assert_eq $::trace {{accepted 0}} C3-held-events
assert_eq [catch {::orch::finish_tcp_replay server}] 1 C3-server-fin-rejected
assert_eq $::trace {{accepted 0}} C3-no-events-after-rejected-server-close
assert_eq [::orch::finish_tcp_replay client] {} C3-no-forward
assert_eq $::trace {{accepted 0} {client 0 ab 2} {closed 0}} C3-fin-events

set ::side none
reset_case
::orch::start_tcp_replay
assert_eq $::trace {{accepted 0} {connected 1}} S0-attachment
assert_eq [::orch::receive_tcp_chunk client srv] srv S0-client-forward
assert_eq [::orch::receive_tcp_chunk server ab] ab S0-first-forward
assert_eq [::orch::receive_tcp_chunk server cd] cd S0-second-forward
assert_eq $::trace {{accepted 0} {connected 1}} S0-events
assert_eq [lsearch -exact [::itest::get_fired_events] SERVER_DATA] -1 S0-no-data-event
::orch::finish_tcp_replay

set ::side server
foreach ::release {1 0} case {S1 S2} {
    reset_case
    ::orch::load_irule {
        when SERVER_DATA {
            lappend ::trace [list server [expr {[::orch::backend_connection_id] != 0}] \
                [TCP::payload] [TCP::payload length] [clientside {TCP::payload}] [serverside {TCP::payload}]]
            if {$::release} { lappend ::trace [list release [TCP::release] [TCP::payload length]] }
        }
    }
    ::orch::start_tcp_replay
    assert_eq $::trace {{accepted 0} {connected 1}} $case-attachment
    assert_eq [::orch::receive_tcp_chunk client srv] srv $case-client-forward
    assert_eq [::orch::receive_tcp_chunk server ab] {} $case-first-hold
    assert_eq $::trace {{accepted 0} {connected 1}} $case-held-events
    assert_eq [::orch::receive_tcp_chunk server cd] abcd $case-forward
    set expected {{accepted 0} {connected 1} {server 1 abcd 4 {} abcd}}
    if {$::release} { lappend expected {release 4 0} }
    assert_eq $::trace $expected $case-order
    assert_eq $::state::connection::server_payload {} $case-clear
    ::orch::finish_tcp_replay
    assert_eq [lrange $::trace [llength $expected] end] {{server_closed 1} {closed 1}} $case-default-close-order
}

set result {STATE-8 arrivals OK}
