# STATE-3 stream order, backend connection use and Tcl frames on BIG-IP VE
# 21.1.0.1 build 0.0.26, including distinct stream IDs on the H2-to-H2 stack.
proc assert_equal {actual expected label} {
    if {$actual ne $expected} { error "$label: expected <$expected>, got <$actual>" }
}

proc replay_field {result key} {
    return [lindex $result [expr {[lsearch -exact $result $key] + 1}]]
}

::orch::init -tmos_version 21.1.0.1
::orch::load_irule {
    when HTTP_REQUEST priority 100 {
        set old [expr {[info exists marker] ? $marker : "-"}]
        set old_array [expr {[info exists values(marker)] ? $values(marker) : "-"}]
        set marker [HTTP::header value X-Marker]
        set values(marker) $marker
        lappend ::requests [list [HTTP2::stream] $marker $old $old_array [HTTP::has_responded] [HTTP::host] [HTTP::header value Host] [HTTP::header count Host]]
        lappend ::header_views [list $marker [HTTP::version] [HTTP::header names]]
        if {[HTTP::path] eq "/local"} { HTTP::respond 200 content $marker; return }
    }
    when HTTP_REQUEST priority 900 {
        lappend ::commitment [list $marker [HTTP::has_responded]]
    }
    when HTTP_RESPONSE {
        set stream_code [catch {HTTP2::stream} response_stream]
        lappend ::responses [list [HTTP::header value X-Backend] $marker $values(marker) $stream_code $response_stream [HTTP::header value X-Marker] [HTTP::status] [HTTP::has_responded]]
        if {[HTTP::header exists X-Backend-Stream]} {
            lappend ::response_stream_pairs [list $response_stream [HTTP::header value X-Backend-Stream]]
        }
    }
}

proc request {stream context path marker {authority api.example.test} {extra {}}} {
    return [::orch::begin_http2_stream $stream $context $path $authority [linsert $extra 0 X-Marker $marker]]
}

proc reply {stream marker {server_stream {}}} {
    set headers [list X-Backend $marker]
    if {$server_stream ne ""} { lappend headers X-Backend-Stream $server_stream }
    return [::orch::complete_http2_stream $stream 200 $headers $server_stream]
}

::orch::configure -profiles {TCP HTTP CLIENTSSL HTTP2}
assert_equal [catch {::orch::start_http2_replay 2.0}] 1 backend-profile
::orch::start_http2_replay 1.1
set a [replay_field [request 1 1 /a A] backend_connection]
assert_equal [catch {request 3 1 /b B}] 1 busy-context
set b [replay_field [request 3 2 /b B Explicit.Authority.:443 {host Other.TEST:8443}] backend_connection]
assert_equal [expr {$a ne $b}] 1 overlapping-attachments
assert_equal [lindex $::requests end] {3 B - - 0 Other.TEST:8443 Other.TEST:8443 1} explicit-host
assert_equal [lindex $::header_views end] {B 2.0 {Host x-marker}} explicit-header-view
assert_equal [catch {reply 3 B 1}] 1 no-stream-id-on-h1-backend
assert_equal [replay_field [reply 3 B] backend_connection] $b completed-b-attachment
assert_equal [lindex $::responses end] {B B B 1 {ERR_NOT_SUPPORTED (line 1)} {} 200 0} completed-b-frame

set c [request 5 2 /c C {[2001:db8::1]:8443}]
assert_equal [replay_field $c backend_connection] $b reused-b-attachment
assert_equal [lindex $::requests end] {5 C B B 0 {[2001:db8::1]:8443} {[2001:db8::1]:8443} 1} reused-b-frame
assert_equal [lindex $::header_views end] {C 2.0 {Host x-marker}} projected-header-view
reply 5 C
assert_equal [replay_field [reply 1 A] backend_connection] $a completed-a-attachment
assert_equal [lindex $::responses end] {A A A 1 {ERR_NOT_SUPPORTED (line 1)} {} 200 0} completed-a-frame
assert_equal [replay_field [request 7 1 /d D] backend_connection] $a reused-a-attachment
assert_equal [lindex $::requests end] {7 D A A 0 api.example.test api.example.test 1} reused-a-frame
reply 7 D

::orch::start_http2_replay 1.1
set local [request 1 1 /local Local]
assert_equal [lindex $::requests end] {1 Local - - 0 api.example.test api.example.test 1} fresh-connection
assert_equal [replay_field $local backend_connection] {} local-no-backend
assert_equal [replay_field $local local_response] 1 local-commitment
assert_equal [lindex $::commitment end] {Local 1} same-event-commitment
assert_equal [catch {reply 1 Local}] 1 local-no-backend-event
set sequential [request 3 1 /ordinary Ordinary]
assert_equal [lindex $::requests end] {3 Ordinary Local Local 0 api.example.test api.example.test 1} reused-local-frame
assert_equal [expr {[replay_field $sequential backend_connection] ne $a}] 1 new-client-attachment
set local [request 5 2 /local Overlap]
assert_equal [lindex $::requests end] {5 Overlap - - 0 api.example.test api.example.test 1} overlapping-local-frame
assert_equal [replay_field $local backend_connection] {} overlapping-local-no-backend
reply 3 Ordinary
assert_equal [lindex $::responses end] {Ordinary Ordinary Ordinary 1 {ERR_NOT_SUPPORTED (line 1)} {} 200 0} response-after-overlapping-local

::orch::configure -profiles {TCP HTTP CLIENTSSL HTTP2 HTTPROUTER}
::orch::start_http2_replay 2.0
set backend [replay_field [request 1 {} /a A] backend_connection]
assert_equal [replay_field [request 3 {} /b B] backend_connection] $backend shared-backend
assert_equal [lindex $::requests end] {3 B - - 0 api.example.test api.example.test 1} new-h2-frame
reply 3 B 3
assert_equal [lindex $::responses end] {B B B 0 3 {} 200 0} matching-h2-stream
assert_equal [lindex $::response_stream_pairs end] {3 3} matching-h2-echo
assert_equal [replay_field [request 5 {} /c C Example.TEST.] backend_connection] $backend reused-h2-backend
assert_equal [lindex $::requests end] {5 C - - 0 Example.TEST. Example.TEST. 1} fresh-frame-after-h2-completion
reply 5 C
reply 1 A
assert_equal [lindex $::responses end] {A A A 0 1 {} 200 0} restored-h2-frame

::orch::start_http2_replay 2.0
set local [request 1 {} /local H2Local]
assert_equal [lindex $::requests end] {1 H2Local - - 0 api.example.test api.example.test 1} h2-local-stream
assert_equal [replay_field $local backend_connection] {} h2-local-no-backend
assert_equal [replay_field $local local_response] 1 h2-local-committed
set forwarded [request 3 {} /fwd H2Forwarded]
assert_equal [lindex $::requests end] {3 H2Forwarded - - 0 api.example.test api.example.test 1} h2-forwarded-client-id
assert_equal [catch {reply 1 H2Forwarded 1}] 1 response-key-is-client-stream
assert_equal [catch {reply 3 H2Forwarded 2}] 1 rejects-even-server-id
set completed [reply 3 H2Forwarded 1]
assert_equal [replay_field $completed stream] 3 h2-completed-client-id
assert_equal [replay_field $completed backend_connection] [replay_field $forwarded backend_connection] h2-forwarded-backend
assert_equal [lindex $::responses end] {H2Forwarded H2Forwarded H2Forwarded 0 1 {} 200 0} h2-server-stream-and-frame
assert_equal [lindex $::response_stream_pairs end] {1 1} distinct-h2-echo
assert_equal [catch {reply 3 H2Forwarded 1}] 1 h2-completes-once

::orch::close_connection
assert_equal [catch {request 7 {} /d D}] 1 closed-replay
set result {STATE-3 replay OK}
