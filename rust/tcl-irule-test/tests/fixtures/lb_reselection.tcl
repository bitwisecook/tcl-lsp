# STATE-4: BIG-IP VE 21.1.0.1 build 0.0.26, LTM HTTP/1.1.
proc assert_eq {actual expected label} {
    if {$actual ne $expected} { error "$label: expected <$expected>, got <$actual>" }
}

proc event_names {result} {
    set names [list]
    foreach {name values} $result {
        lappend names $name
        array set event $values
        foreach handler $event(handlers) {
            array set completion $handler
            if {$completion(code) != 0} { error "handler failed: $handler" }
        }
    }
    return $names
}

set rule {
    when CLIENT_ACCEPTED { set attempt 0 }
    when HTTP_REQUEST { pool /Common/test_pool member 192.0.2.10 8081 }
    when LB_SELECTED {
        incr attempt
        lappend ::trace [list selected $attempt [LB::server]]
        if {$attempt == 2 && $::choice eq "changed"} {
            node 192.0.2.20 8080
        }
    }
    when SERVER_CONNECTED {
        lappend ::trace [list attached $::state::connection::server_addr $::state::connection::server_port]
    }
    when HTTP_RESPONSE { lappend ::trace [list response [HTTP::status]] }
}
set failure_handler {
    when LB_FAILED {
        lappend ::trace [list failed $attempt [LB::server]]
        switch -exact -- $::choice {
            bare { set code [catch {LB::reselect} result] }
            pool - ambiguous - changed { set code [catch {LB::reselect pool /Common/test_pool} result] }
            member {
                set code [catch {LB::reselect pool /Common/test_pool member 192.0.2.10 8080} result]
            }
        }
        if {$::choice ne "none"} {
            lappend ::trace [list reselect $code $result [LB::server]]
        }
    }
}

::orch::init -tmos_version 21.1.0.1
foreach choice {none bare pool member no_handler ordinary ambiguous changed} {
    ::orch::reset
    ::orch::configure -profiles {TCP HTTP}
    set ::trace [list]
    set failed 192.0.2.10:8081
    set live 192.0.2.10:8080
    set failed_tuple [list /Common/test_pool 192.0.2.10 8081]
    set live_tuple [list /Common/test_pool 192.0.2.10 8080]
    set members [list $live $failed]
    if {$choice eq "ambiguous"} {
        lappend members 192.0.2.11:8080
        ::state::lb::set_node_status 192.0.2.11:8080 up
    }
    ::state::lb::add_pool /Common/test_pool $members
    ::state::lb::set_node_status $failed down
    ::state::lb::set_node_status $live up
    if {$choice eq "no_handler"} {
        ::orch::load_irule $rule
    } else {
        ::orch::load_irule "$rule\n$failure_handler"
    }
    if {$choice eq "ordinary"} {
        set names [event_names [::orch::run_http_request]]
        assert_eq $names {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED SERVER_CONNECTED HTTP_RESPONSE} ordinary-events
        assert_eq $::trace {{selected 1 192.0.2.10:8081} {attached 192.0.2.10 8081} {response 200}} ordinary-trace
        continue
    }
    if {[lsearch -exact {ambiguous changed} $choice] >= 0} {
        assert_eq [catch {::orch::run_http_request -lb_failed_member $failed} reason] 1 $choice-error
        set expected_trace [list [list selected 1 $failed] [list failed 1 $failed_tuple] [list reselect 0 {} $failed_tuple]]
        if {$choice eq "ambiguous"} {
            assert_eq $reason {LB::reselect choice is outside the measured replay} $choice-reason
        } else {
            assert_eq $reason {LB_SELECTED changed the member outside the measured reselection} $choice-reason
            lappend expected_trace [list selected 2 $live_tuple]
        }
        assert_eq $::trace $expected_trace $choice-trace
        assert_eq [::orch::backend_connection_id] 0 $choice-backend
        assert_eq $::state::lb::pending_reselection {} $choice-pending
        continue
    }

    set names [event_names [::orch::run_http_request -lb_failed_member $failed]]
    set expected_events {CLIENT_ACCEPTED HTTP_REQUEST LB_SELECTED}
    set expected_trace [list [list selected 1 $failed]]
    if {$choice ne "no_handler"} {
        lappend expected_events LB_FAILED
        lappend expected_trace [list failed 1 $failed_tuple]
    }
    if {[lsearch -exact {bare pool member} $choice] >= 0} {
        lappend expected_events LB_SELECTED
        lappend expected_trace [list reselect 0 {} $failed_tuple]
    }
    switch -exact -- $choice {
        bare { lappend expected_trace [list selected 2 $failed_tuple] }
        pool - member {
            lappend expected_events SERVER_CONNECTED HTTP_RESPONSE
            lappend expected_trace [list selected 2 $live_tuple] {attached 192.0.2.10 8080} {response 200}
        }
    }
    assert_eq $names $expected_events $choice-events
    assert_eq $::trace $expected_trace $choice-trace
    assert_eq [expr {[::orch::backend_connection_id] != 0}] [expr {[lsearch -exact {pool member} $choice] >= 0}] $choice-backend
    assert_eq $::state::lb::pending_reselection {} $choice-pending
}

set field_rule {
    when HTTP_REQUEST {
        switch -exact -- $::field_case {
            ports { pool /Common/pa member 192.0.2.80 19985 }
            addrs { pool /Common/pb member 192.0.2.251 19984 }
            xpool { pool /Common/pa member 192.0.2.80 19985 }
            unknown { pool /Common/pa member 192.0.2.80 19985 }
        }
    }
    when LB_FAILED {
        lappend ::field_trace [list failed-before [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
        switch -exact -- $::field_case {
            ports { set code [catch {LB::reselect pool /Common/pa member 192.0.2.80 19984} result] }
            addrs { set code [catch {LB::reselect pool /Common/pb member 192.0.2.80 19984} result] }
            xpool { set code [catch {LB::reselect pool /Common/pc member 192.0.2.80 19984} result] }
            unknown { set code [catch {LB::reselect pool /Common/missing member 192.0.2.80 19984} result] }
        }
        lappend ::field_trace [list failed-after $code $result [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
    }
    when LB_SELECTED {
        if {[llength $::state::lb::reselection_target] != 0} {
            lappend ::field_trace [list selected [LB::server] [LB::server pool] \
                [LB::server addr] [LB::server port]]
        }
    }
    when HTTP_RESPONSE {
        lappend ::field_trace [list response [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
    }
}

foreach ::field_case {ports addrs xpool unknown} {
    ::orch::reset
    ::orch::configure -profiles {TCP HTTP}
    set ::field_trace [list]
    ::state::lb::add_pool /Common/pa {192.0.2.80:19985 192.0.2.80:19984}
    ::state::lb::add_pool /Common/pb {192.0.2.251:19984 192.0.2.80:19984}
    ::state::lb::add_pool /Common/pc {192.0.2.80:19984}
    ::state::lb::set_node_status 192.0.2.80:19985 down
    ::state::lb::set_node_status 192.0.2.251:19984 down
    ::state::lb::set_node_status 192.0.2.80:19984 up
    ::orch::load_irule $field_rule
    set failed [expr {$::field_case eq "addrs" ? "192.0.2.251:19984" : "192.0.2.80:19985"}]
    set tuple [switch -exact -- $::field_case {
        ports { list /Common/pa 192.0.2.80 19985 }
        addrs { list /Common/pb 192.0.2.251 19984 }
        xpool - unknown { list /Common/pa 192.0.2.80 19985 }
    }]
    if {$::field_case eq "unknown"} {
        assert_eq [catch {::orch::run_http_request -lb_failed_member $failed} reason] 1 unknown-target
        assert_eq $reason {LB::reselect choice is outside the measured replay} unknown-target-reason
        assert_eq [lrange $::field_trace 0 1] [list \
            [list failed-before $tuple [lindex $tuple 0] [lindex $tuple 1] [lindex $tuple 2]] \
            [list failed-after 0 {} $tuple [lindex $tuple 0] [lindex $tuple 1] [lindex $tuple 2]]] unknown-target-reads
        assert_eq [::orch::backend_connection_id] 0 unknown-target-backend
        continue
    }
    ::orch::run_http_request -lb_failed_member $failed
    set requested_pool [expr {$::field_case eq "xpool" ? "/Common/pc" : [lindex $tuple 0]}]
    set requested_tuple [list $requested_pool 192.0.2.80 19984]
    set expected [list \
        [list failed-before $tuple [lindex $tuple 0] [lindex $tuple 1] [lindex $tuple 2]] \
        [list failed-after 0 {} $tuple [lindex $tuple 0] [lindex $tuple 1] [lindex $tuple 2]] \
        [list selected $requested_tuple [lindex $requested_tuple 0] \
            [lindex $requested_tuple 1] [lindex $requested_tuple 2]] \
        [list response $requested_tuple [lindex $requested_tuple 0] \
            [lindex $requested_tuple 1] [lindex $requested_tuple 2]]]
    assert_eq $::field_trace $expected $::field_case-field-reads
}

# Synthetic controls: unsupported selection mutations fail closed instead of
# producing a replay result that was not measured on the appliance.
set mutation_rule {
    when HTTP_REQUEST { pool /Common/test_pool member 192.0.2.10 8081 }
    when LB_FAILED {
        lappend ::mutation_trace [list failed-before [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
        set code [catch {LB::reselect pool /Common/test_pool member 192.0.2.10 8080} result]
        switch -exact -- $::mutation_case {
            failed_node { node 192.0.2.11 8080 }
            failed_pool { pool /Common/alternate_pool member 192.0.2.10 8081 }
        }
        lappend ::mutation_trace [list failed-after $code [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
    }
    when LB_SELECTED {
        if {[llength $::state::lb::reselection_target] != 0} {
            lappend ::mutation_trace [list selected [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
        if {$::mutation_case eq "selected_pool"} {
            pool /Common/alternate_pool member 192.0.2.10 8080
        }
        }
    }
    when HTTP_RESPONSE {
        lappend ::mutation_trace [list response [LB::server] [LB::server pool] \
            [LB::server addr] [LB::server port]]
        if {$::mutation_case eq "response_pool"} {
            pool /Common/alternate_pool member 192.0.2.10 8080
        }
    }
}
foreach ::mutation_case {failed_node failed_pool selected_pool response_pool} {
    ::orch::reset
    ::orch::configure -profiles {TCP HTTP}
    set ::mutation_trace [list]
    ::state::lb::add_pool /Common/test_pool {192.0.2.10:8081 192.0.2.10:8080}
    ::state::lb::add_pool /Common/alternate_pool {192.0.2.10:8081 192.0.2.10:8080}
    ::state::lb::set_node_status 192.0.2.10:8081 down
    ::state::lb::set_node_status 192.0.2.10:8080 up
    ::orch::load_irule $mutation_rule
    set mutation_code [catch {::orch::run_http_request -lb_failed_member 192.0.2.10:8081} reason]
    assert_eq $mutation_code 1 $mutation_case-error
    if {$mutation_case eq "failed_node" || $mutation_case eq "failed_pool"} {
        assert_eq $reason {LB_FAILED changed the member outside the measured reselection} $mutation_case-reason
    } elseif {$mutation_case eq "selected_pool"} {
        assert_eq $reason {LB_SELECTED changed the member outside the measured reselection} $mutation_case-reason
    } else {
        assert_eq $reason {HTTP_RESPONSE changed the member outside the measured reselection} $mutation_case-reason
    }
    set failed_tuple [list /Common/test_pool 192.0.2.10 8081]
    set failed_trace [list \
        [list failed-before $failed_tuple /Common/test_pool 192.0.2.10 8081] \
        [list failed-after 0 $failed_tuple /Common/test_pool 192.0.2.10 8081]]
    if {$mutation_case eq "selected_pool" || $mutation_case eq "response_pool"} {
        lappend failed_trace [list selected [list /Common/test_pool 192.0.2.10 8080] \
            /Common/test_pool 192.0.2.10 8080]
    }
    if {$mutation_case eq "response_pool"} {
        lappend failed_trace [list response [list /Common/test_pool 192.0.2.10 8080] \
            /Common/test_pool 192.0.2.10 8080]
    }
    assert_eq $::mutation_trace $failed_trace $mutation_case-failed-snapshot
    if {$mutation_case ne "response_pool"} {
        assert_eq [::orch::backend_connection_id] 0 $mutation_case-no-backend
    }
}

# The legacy mock keeps its string return in ordinary, non-reselection events.
::orch::reset
::orch::configure -profiles {TCP HTTP}
set ::field_trace [list]
::state::lb::add_pool /Common/test_pool {192.0.2.10:8081}
::orch::load_irule {
    when HTTP_REQUEST { pool /Common/test_pool member 192.0.2.10 8081 }
    when LB_SELECTED {
        lappend ::field_trace [list selected [LB::server] [LB::server pool] [LB::server addr] [LB::server port]]
    }
    when HTTP_RESPONSE {
        lappend ::field_trace [list response [LB::server] [LB::server pool] [LB::server addr] [LB::server port]]
    }
}
::orch::run_http_request
assert_eq $::field_trace {{selected 192.0.2.10:8081 192.0.2.10:8081 192.0.2.10:8081 192.0.2.10:8081} {response 192.0.2.10:8081 192.0.2.10:8081 192.0.2.10:8081 192.0.2.10:8081}} legacy-lb-server

::orch::reset
::orch::init -tmos_version 16.1.0
::orch::configure -profiles {TCP HTTP}
assert_eq [catch {::orch::run_http_request -lb_failed_member 192.0.2.10:8081} reason] 1 stock-version
assert_eq $reason {lb_failed_member requires the BIG-IP 21.1.0.1 TCP and HTTP replay} stock-reason
set result {STATE-4 reselection OK}
