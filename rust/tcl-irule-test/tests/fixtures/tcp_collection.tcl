# STATE-8: BIG-IP VE 21.1.0.1, TCP-only data-event replay.
proc assert_eq {actual expected label} {
    if {$actual ne $expected} {error "$label: expected <$expected>, got <$actual>"}
}
::orch::init -tmos_version 21.1.0.1
::orch::configure -profiles {TCP}
::orch::load_irule {
    when CLIENT_ACCEPTED { TCP::collect 4 }
    when CLIENT_DATA {
        lappend ::trace [list client [TCP::payload] [TCP::payload length] [TCP::release] [TCP::payload length]]
    }
    when SERVER_CONNECTED { TCP::collect 4 }
    when SERVER_DATA {
        lappend ::trace [list server [TCP::payload] [TCP::payload length]]
    }
}
set ::trace {}
::itest::fire_event CLIENT_ACCEPTED
set ::state::connection::client_payload abcd
::itest::fire_event CLIENT_DATA
assert_eq $::trace {{client abcd 4 4 0}} explicit-release
assert_eq $::state::connection::client_payload {} client-cleared
::itest::fire_event SERVER_CONNECTED
set ::state::connection::server_payload abcd
::itest::fire_event SERVER_DATA
assert_eq $::trace {{client abcd 4 4 0} {server abcd 4}} server-payload
assert_eq $::state::connection::server_payload {} implicit-release
set ::state::connection::client_payload untouched
set ::state::connection::server_payload xy
::itest::fire_event SERVER_DATA
assert_eq $::state::connection::client_payload untouched side-isolation
assert_eq $::state::connection::server_payload xy uncollected-control
set result {STATE-8 replay OK}
