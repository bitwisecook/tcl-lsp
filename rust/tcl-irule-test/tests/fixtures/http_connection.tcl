# S4: BIG-IP VE 21.1.0.1 build 0.0.26, LTM HTTP/1.1.
proc assert_eq {actual expected label} {
    if {$actual ne $expected} {error "$label: expected <$expected>, got <$actual>"}
}
proc event_names {result} {
    set names {}
    foreach {name values} $result {
        lappend names $name
        array set event_values $values
        foreach handler $event_values(handlers) {
            array set handler_values $handler
            if {$handler_values(code) != 0} {error "handler failed: $handler"}
        }
    }
    return $names
}
::orch::init -tmos_version 21.1.0.1
foreach profile_set {{TCP HTTP} {HTTP TCP ONECONNECT}} {
    ::orch::reset
    ::orch::configure -profiles $profile_set
    ::orch::load_irule {
        when CLIENT_ACCEPTED { set counter 0 }
        when HTTP_REQUEST {
            incr counter
            if {[HTTP::uri] eq "/first"} {
                set prior_marker [HTTP::header X-Probe]
                set other(key) value
            }
            if {[info exists prior_marker]} {
                set ::observed [list $prior_marker [info exists other(key)] $counter]
            } else {
                set ::observed {}
            }
        }
        when LB_SELECTED {}
        when SERVER_CONNECTED {}
        when HTTP_RESPONSE {
            if {[info exists prior_marker]} { set ::response_marker $prior_marker }
        }
    }
    set names [event_names [::orch::run_http_request -uri /first -headers {X-Probe first}]]
    assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SERVER_CONNECTED HTTP_RESPONSE} first
    assert_eq $::response_marker first response
    set backend [::orch::backend_connection_id]
    set names [event_names [::orch::run_next_request -uri /second]]
    if {[llength $profile_set] == 3} {
        assert_eq $names {HTTP_REQUEST LB_SELECTED HTTP_RESPONSE} second-oneconnect
    } else {
        assert_eq $names {HTTP_REQUEST HTTP_RESPONSE} second-plain
    }
    assert_eq [::orch::backend_connection_id] $backend reuse
    assert_eq $::observed {first 1 2} marker
    ::orch::close_connection
    set names [event_names [::orch::run_http_request -uri /second]]
    assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SERVER_CONNECTED HTTP_RESPONSE} fresh
    assert_eq $::observed {} fresh-marker
    assert_eq [expr {[::orch::backend_connection_id] != $backend}] 1 fresh-backend
}
::orch::reset
::orch::configure -profiles {TCP HTTP}
set ::enable_retry 1
set ::retry_lifecycle {}
::orch::load_irule {
    when CLIENT_ACCEPTED { set count 0; set retries 0 }
    when HTTP_REQUEST {
        incr count
        if {$retries == 0} { set saved [HTTP::request] }
        lappend ::request_trace [list [HTTP::uri] [HTTP::header X-Probe] $retries [HTTP::has_responded] [expr {$saved eq [HTTP::request]}]]
    }
    when LB_SELECTED {}
    when SERVER_CONNECTED { lappend ::backend_trace [::orch::backend_connection_id] }
    when SERVER_CLOSED { lappend ::retry_lifecycle [list closed $count] }
    when HTTP_RESPONSE {
        lappend ::response_trace [list [HTTP::status] [HTTP::has_responded]]
        lappend ::retry_lifecycle [list response [HTTP::status] $count]
        if {$::enable_retry && [HTTP::status] == 503 && $retries == 0} {
            incr retries
            set ::retry_value [HTTP::retry $saved]
            set ::retry_responded [HTTP::has_responded]
        }
    }
}
set names [event_names [::orch::run_http_request -uri /retry -headers {X-Probe retry} -response_status 503 -retry_response_status 200]]
assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SERVER_CONNECTED HTTP_RESPONSE HTTP_REQUEST LB_SELECTED SERVER_CONNECTED SERVER_CLOSED HTTP_RESPONSE} retry-events
assert_eq $::retry_lifecycle {{response 503 1} {closed 2} {response 200 2}} retry-lifecycle
assert_eq $::request_trace {{/retry retry 0 0 1} {/retry retry 1 0 1}} replay-request
assert_eq $::response_trace {{503 0} {200 0}} replay-response
assert_eq [expr {[lindex $::backend_trace 0] != [lindex $::backend_trace 1]}] 1 replay-backend
assert_eq $::retry_value {} retry-value
assert_eq $::retry_responded 0 retry-responded
assert_eq $::state::http::response::status 200 client-status
::orch::close_connection
set ::enable_retry 0
set ::backend_trace {}
set ::request_trace {}
set ::response_trace {}
set ::retry_lifecycle {}
set names [event_names [::orch::run_http_request -uri /retry -headers {X-Probe retry} -response_status 503 -retry_response_status 200]]
assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SERVER_CONNECTED HTTP_RESPONSE} no-retry-events
assert_eq $::response_trace {{503 0}} no-retry-response
assert_eq $::retry_lifecycle {{response 503 1}} no-retry-lifecycle
assert_eq $::state::http::response::status 503 no-retry-client-status

::orch::reset
::orch::configure -profiles {TCP HTTP}
set ::retry_lifecycle {}
::orch::load_irule {
    when CLIENT_ACCEPTED { set count 0 }
    when HTTP_REQUEST {
        incr count
        if {$count == 1} { set saved [HTTP::request] }
    }
    when SERVER_CLOSED { lappend ::retry_lifecycle [list closed $count] }
    when HTTP_RESPONSE {
        lappend ::retry_lifecycle [list response [HTTP::status] $count]
        if {[HTTP::status] == 503} { HTTP::retry $saved }
    }
}
set names [event_names [::orch::run_http_request -response_status 503 -retry_response_status 200]]
assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST HTTP_RESPONSE HTTP_REQUEST SERVER_CLOSED HTTP_RESPONSE} retry-without-connected-handler
assert_eq $::retry_lifecycle {{response 503 1} {closed 2} {response 200 2}} close-without-connected-handler

::orch::reset
::orch::init -tmos_version 16.1.0
::orch::configure -profiles {TCP HTTP}
::orch::load_irule {
    when HTTP_REQUEST {
        set ::stock_marker [info exists stock_marker]
        set stock_marker some-marker
    }
    when LB_SELECTED {}
    when SERVER_CONNECTED {}
}
event_names [::orch::run_http_request -uri /first]
set names [event_names [::orch::run_next_request -uri /second]]
assert_eq $names {HTTP_REQUEST LB_SELECTED SERVER_CONNECTED} stock-events
assert_eq $::stock_marker 0 stock-frame
set result "S4 replay OK"
