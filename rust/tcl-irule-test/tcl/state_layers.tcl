# state_layers.tcl -- Protocol state machines for iRule test framework
#
# Each layer maintains the state that iRule commands can read and modify.
# The orchestrator sets state before firing events; iRule commands read
# from and write to these state dictionaries.
#
# Layers:
#   ::state::connection   - L4 TCP/UDP connection properties
#   ::state::tls          - TLS handshake state (client + server side)
#   ::state::http         - HTTP request/response state
#   ::state::lb           - Load-balancing decisions
#   ::state::persist      - Persistence state
#   ::state::stats        - Counters and statistics
#
# The orchestrator resets per-request state between HTTP transactions
# while preserving connection-scoped state.

namespace eval ::state {

    # ── Connection layer (L4) ─────────────────────────────────────────
    #
    # Stable for the lifetime of the TCP connection.
    # Set by the orchestrator before CLIENT_ACCEPTED.

    namespace eval connection {
        variable client_addr    "10.0.0.1"
        variable client_port    12345
        variable server_addr    "0.0.0.0"
        variable server_port    0
        variable local_addr     "192.168.1.100"
        variable local_port     443
        variable remote_addr    ""
        variable remote_port    0
        variable vip_addr       "192.168.1.100"
        variable vip_port       443
        variable protocol       6   ;# IPPROTO_TCP
        variable transport      "tcp"
        variable mss            1460
        variable ttl            64
        variable tos            0
        variable bandwidth      0
        variable rtt            0
        variable idle_timeout   300
        variable client_payload ""
        variable server_payload ""
        variable tcp_collect_client 0
        variable tcp_collect_server 0
        variable tcp_collect_client_generation 0
        variable tcp_collect_server_generation 0

        proc measured_tcp {} {
            return [expr {[info exists ::tmm::tmos_version] &&
                $::tmm::tmos_version eq "21.1.0.1" &&
                [info exists ::orch::config(profiles)] &&
                [lsort [string toupper $::orch::config(profiles)]] eq {TCP}}]
        }

        proc tcp_side {event} {
            if {[string match SERVER_* $event]} { return server }
            return client
        }

        # TCP options (for TCP::option get/set)
        variable tcp_options
        array set tcp_options {}

        # Connection state machine
        variable state          "new"   ;# new, established, closing, closed

        proc reset {} {
            variable client_addr    "10.0.0.1"
            variable client_port    12345
            variable server_addr    "0.0.0.0"
            variable server_port    0
            variable local_addr     "192.168.1.100"
            variable local_port     443
            variable remote_addr    ""
            variable remote_port    0
            variable vip_addr       "192.168.1.100"
            variable vip_port       443
            variable protocol       6
            variable transport      "tcp"
            variable mss            1460
            variable ttl            64
            variable tos            0
            variable bandwidth      0
            variable rtt            0
            variable idle_timeout   300
            variable client_payload ""
            variable server_payload ""
            variable tcp_collect_client 0
            variable tcp_collect_server 0
            variable tcp_collect_client_generation 0
            variable tcp_collect_server_generation 0
            variable tcp_options
            array unset tcp_options
            variable state          "new"
        }

        proc configure {args} {
            foreach {key val} $args {
                set varname [string trimleft $key -]
                variable $varname
                set $varname $val
            }
        }


    }

    # ── TLS layer ─────────────────────────────────────────────────────
    #
    # Populated during TLS handshake events.
    # Client-side TLS state (CLIENTSSL_* events):

    namespace eval tls {

        namespace eval client {
            variable sni            ""
            variable cipher_name    "ECDHE-RSA-AES128-GCM-SHA256"
            variable cipher_bits    128
            variable cipher_version "TLSv1.2"
            variable cert_subject   ""
            variable cert_issuer    ""
            variable cert_serial    ""
            variable cert_hash      ""
            variable cert_count     0
            variable extensions     {}
            variable alpn           ""
            variable handshake_done 0
            variable session_id     ""

            proc reset {} {
                variable sni            ""
                variable cipher_name    "ECDHE-RSA-AES128-GCM-SHA256"
                variable cipher_bits    128
                variable cipher_version "TLSv1.2"
                variable cert_subject   ""
                variable cert_issuer    ""
                variable cert_serial    ""
                variable cert_hash      ""
                variable cert_count     0
                variable extensions     {}
                variable alpn           ""
                variable handshake_done 0
                variable session_id     ""
            }

            proc configure {args} {
                foreach {key val} $args {
                    set varname [string trimleft $key -]
                    variable $varname
                    set $varname $val
                }
            }
        }

        namespace eval server {
            variable sni            ""
            variable cipher_name    "ECDHE-RSA-AES128-GCM-SHA256"
            variable cipher_bits    128
            variable cipher_version "TLSv1.2"
            variable cert_subject   ""
            variable cert_issuer    ""
            variable cert_serial    ""
            variable cert_hash      ""
            variable cert_count     0
            variable extensions     {}
            variable alpn           ""
            variable handshake_done 0
            variable session_id     ""

            proc reset {} {
                variable sni            ""
                variable cipher_name    "ECDHE-RSA-AES128-GCM-SHA256"
                variable cipher_bits    128
                variable cipher_version "TLSv1.2"
                variable cert_subject   ""
                variable cert_issuer    ""
                variable cert_serial    ""
                variable cert_hash      ""
                variable cert_count     0
                variable extensions     {}
                variable alpn           ""
                variable handshake_done 0
                variable session_id     ""
            }

            proc configure {args} {
                foreach {key val} $args {
                    set varname [string trimleft $key -]
                    variable $varname
                    set $varname $val
                }
            }
        }

        proc reset {} {
            client::reset
            server::reset
        }
    }

    # ── HTTP layer ────────────────────────────────────────────────────
    #
    # Per-request state: reset between HTTP transactions on keep-alive.

    namespace eval http {

        namespace eval request {
            variable method     "GET"
            variable uri        "/"
            variable path       "/"
            variable query      ""
            variable target_scheme_authority ""
            variable version    "1.1"
            variable host       ""
            variable headers    {}  ;# dict: header-name -> value-list
            variable payload    ""
            variable payload_length 0
            variable content_type ""
            variable is_keepalive 1
            variable truncated  0
            variable redirect   ""  ;# set by HTTP::redirect

            proc reset {} {
                variable method     "GET"
                variable uri        "/"
                variable path       "/"
                variable query      ""
                variable target_scheme_authority ""
                variable version    "1.1"
                variable host       ""
                variable headers    {}
                variable payload    ""
                variable payload_length 0
                variable content_type ""
                variable is_keepalive 1
                variable truncated  0
                variable redirect   ""
            }

            proc configure {args} {
                foreach {key val} $args {
                    set varname [string trimleft $key -]
                    variable $varname
                    set $varname $val
                }
                # Derive path and query from uri if not explicitly set
                variable uri
                # ([lsearch] rather than `in`/`ni`: the membership operators
                # are 8.5+ and the harness compiles under the TMM's 8.4.)
                if {[lsearch -exact $args "-uri"] >= 0
                    && [lsearch -exact $args "-path"] < 0} {
                    set_target $uri
                }
            }

            proc set_target {value} {
                variable uri
                variable path
                variable query
                variable target_scheme_authority ""
                set uri $value
                set separator [string first "?" $uri]
                if {$separator >= 0} {
                    set path [string range $uri 0 [expr {$separator - 1}]]
                    set query [string range $uri [expr {$separator + 1}] end]
                } else {
                    set path $uri
                    set query ""
                }
                if {$::tmm::tmos_version eq "21.1.0.1" &&
                    [regexp {^(https?://[^/]+)(/.*)$} $path -> authority component]} {
                    set target_scheme_authority $authority
                    set path $component
                }
            }

            proc set_path {value} {
                variable uri
                variable path
                variable target_scheme_authority
                set path $value
                set separator [string first "?" $uri]
                if {$separator >= 0} {
                    set uri "${target_scheme_authority}${path}[string range $uri $separator end]"
                } else {
                    set uri "${target_scheme_authority}${path}"
                }
            }

            proc set_query {value} {
                variable uri
                variable path
                variable query
                variable target_scheme_authority
                set query $value
                set uri "${target_scheme_authority}${path}"
                if {$query ne ""} {
                    append uri ? $query
                }
            }

            # Get/set a header value (case-insensitive)
            proc header {op name args} {
                variable headers
                set lname [string tolower $name]
                switch -exact -- $op {
                    get {
                        if {[dict exists $headers $lname]} {
                            return [lindex [dict get $headers $lname] 0]
                        }
                        return ""
                    }
                    values {
                        if {[dict exists $headers $lname]} {
                            return [dict get $headers $lname]
                        }
                        return {}
                    }
                    set {
                        dict set headers $lname [list [lindex $args 0]]
                    }
                    insert {
                        if {[dict exists $headers $lname]} {
                            set existing [dict get $headers $lname]
                            lappend existing [lindex $args 0]
                            dict set headers $lname $existing
                        } else {
                            dict set headers $lname [list [lindex $args 0]]
                        }
                    }
                    remove {
                        dict unset headers $lname
                    }
                    count {
                        if {[dict exists $headers $lname]} {
                            return [llength [dict get $headers $lname]]
                        }
                        return 0
                    }
                    exists {
                        return [dict exists $headers $lname]
                    }
                }
            }
        }

        namespace eval response {
            variable status     200
            variable reason     "OK"
            variable version    "1.1"
            variable headers    {}  ;# dict: header-name -> value-list
            variable payload    ""
            variable payload_length 0
            variable content_type ""
            variable is_redirect 0

            proc reset {} {
                variable status     200
                variable reason     "OK"
                variable version    "1.1"
                variable headers    {}
                variable payload    ""
                variable payload_length 0
                variable content_type ""
                variable is_redirect 0
            }

            proc configure {args} {
                foreach {key val} $args {
                    set varname [string trimleft $key -]
                    variable $varname
                    set $varname $val
                }
            }

            # Same header ops as request
            proc header {op name args} {
                variable headers
                set lname [string tolower $name]
                switch -exact -- $op {
                    get {
                        if {[dict exists $headers $lname]} {
                            return [lindex [dict get $headers $lname] 0]
                        }
                        return ""
                    }
                    values {
                        if {[dict exists $headers $lname]} {
                            return [dict get $headers $lname]
                        }
                        return {}
                    }
                    set {
                        dict set headers $lname [list [lindex $args 0]]
                    }
                    insert {
                        if {[dict exists $headers $lname]} {
                            set existing [dict get $headers $lname]
                            lappend existing [lindex $args 0]
                            dict set headers $lname $existing
                        } else {
                            dict set headers $lname [list [lindex $args 0]]
                        }
                    }
                    remove {
                        dict unset headers $lname
                    }
                    count {
                        if {[dict exists $headers $lname]} {
                            return [llength [dict get $headers $lname]]
                        }
                        return 0
                    }
                    exists {
                        return [dict exists $headers $lname]
                    }
                }
            }
        }

        # Was a response committed by HTTP::respond or HTTP::redirect?
        variable response_committed 0

        # Collect state
        variable collect_request  0
        variable collect_response 0
        variable collect_request_length  0
        variable collect_response_length 0
        variable collect_request_generation  0
        variable collect_response_generation 0

        proc measured_collection {} {
            if {![info exists ::tmm::tmos_version] ||
                $::tmm::tmos_version ne "21.1.0.1" ||
                ![info exists ::orch::config(profiles)]} {
                return 0
            }
            return [expr {[lsort [string toupper $::orch::config(profiles)]] eq {HTTP TCP}}]
        }

        proc collection_side {event} {
            if {$event eq "HTTP_REQUEST" || $event eq "HTTP_REQUEST_DATA"} { return request }
            if {$event eq "HTTP_RESPONSE" || $event eq "HTTP_RESPONSE_DATA"} { return response }
            return ""
        }

        proc reset_request {} {
            request::reset
            variable collect_request  0
            variable collect_request_length  0
            variable collect_request_generation 0
            variable response_committed 0
        }

        proc reset_response {} {
            response::reset
            variable collect_response 0
            variable collect_response_length 0
            variable collect_response_generation 0
        }

        proc reset {} {
            reset_request
            reset_response
        }
    }

    # ── HTTP/2 layer ────────────────────────────────────────────────────
    #
    # HTTP/2 pseudo-headers and stream state.

    namespace eval http2 {
        variable pseudo_headers {}  ;# dict: :authority, :method, :path, :scheme
        variable stream_id       0
        variable stream_priority 0
        variable replay_backend ""
        variable last_stream    0
        variable active_streams {}
        variable backend_connections {}

        proc reset {} {
            variable pseudo_headers {}
            variable stream_id       0
            variable stream_priority 0
            variable replay_backend ""
            variable last_stream    0
            variable active_streams {}
            variable backend_connections {}
        }

        proc configure {args} {
            foreach {key val} $args {
                set varname [string trimleft $key -]
                variable $varname
                set $varname $val
            }
        }

        # BIG-IP 21.1.0.1 presents :authority as Host unless Host is explicit.
        # Invoke after restoring both request and HTTP/2 state for a stream.
        proc project_authority {} {
            variable pseudo_headers
            if {$::tmm::tmos_version ne "21.1.0.1"} {
                return
            }
            if {[::state::http::request::header exists host]} {
                set host_values [::state::http::request::header values host]
            } elseif {[dict exists $pseudo_headers :authority]} {
                set host_values [list [dict get $pseudo_headers :authority]]
            } else {
                return
            }
            set ::state::http::request::headers [dict merge \
                [dict create host $host_values] $::state::http::request::headers]
            set ::state::http::request::host [lindex $host_values end]
        }
    }

    # ── Load-balancing layer ──────────────────────────────────────────
    #
    # Per-request: reset between HTTP transactions.

    namespace eval lb {
        variable pool           ""  ;# selected pool name
        variable pool_member    ""  ;# selected pool member (addr:port)
        variable node_addr      ""  ;# node address
        variable node_port      0   ;# node port
        variable snat_addr      ""  ;# SNAT translation address
        variable snat_port      0   ;# SNAT translation port
        variable snat_type      ""  ;# automap, snatpool, none
        variable lb_mode        ""  ;# round-robin, etc.
        variable selected       0   ;# has LB decision been made?
        variable detached       0   ;# server-side detached?
        variable replaying_failure 0
        variable pending_reselection [list]
        variable failed_selection [list]
        variable reselection_target [list]

        # Pool state: pool_name -> {members {...} monitor "..." lb_mode "..."}
        variable pools
        array set pools {}

        # Node availability: addr:port -> status (up, down, disabled)
        variable node_status
        array set node_status {}

        proc reset {} {
            variable pool           ""
            variable pool_member    ""
            variable node_addr      ""
            variable node_port      0
            variable snat_addr      ""
            variable snat_port      0
            variable snat_type      ""
            variable lb_mode        ""
            variable selected       0
            variable detached       0
            variable replaying_failure 0
            variable pending_reselection [list]
            variable failed_selection [list]
            variable reselection_target [list]
        }

        proc reset_all {} {
            reset
            variable pools
            array unset pools
            variable node_status
            array unset node_status
        }

        proc configure {args} {
            foreach {key val} $args {
                set varname [string trimleft $key -]
                variable $varname
                set $varname $val
            }
        }

        proc add_pool {name members args} {
            variable pools
            set pool_info [list members $members]
            foreach {key val} $args {
                lappend pool_info [string trimleft $key -] $val
            }
            set pools($name) $pool_info
        }

        proc current_selection {} {
            variable pool
            variable pool_member
            variable node_addr
            variable node_port
            return [list $pool $pool_member $node_addr $node_port]
        }

        proc set_node_status {addr_port status} {
            variable node_status
            set node_status($addr_port) $status
        }

        proc set_member {member} {
            variable pool_member $member
            variable node_addr
            variable node_port
            set colon [string last ":" $member]
            if {$colon >= 0} {
                set node_addr [string range $member 0 [expr {$colon - 1}]]
                set node_port [string range $member [expr {$colon + 1}] end]
            }
        }
    }

    # ── Table command state ───────────────────────────────────────────
    #
    # Simulates the session table (table command).
    # Persistent across connection boundaries.

    namespace eval table {
        # table_name -> {key -> {value timeout lifetime ?inserted touched?}}
        variable tables
        array set tables {}

        proc reset {} {
            variable tables
            array unset tables
        }

        proc set_entry {subtable key value {timeout 0} {lifetime 0}} {
            variable tables
            if {![info exists tables($subtable)]} {
                set tables($subtable) [dict create]
            }
            set entry [list $value $timeout $lifetime]
            if {[measured_scope] && [string is integer -strict $timeout] && $timeout > 0 &&
                [string is integer -strict $lifetime] && $lifetime > 0} {
                set now [::tmm::timer_replay::now]
                lappend entry $now $now
            }
            dict set tables($subtable) $key $entry
        }

        proc measured_scope {} {
            return [expr {[info exists ::tmm::timer_replay::now_ms] &&
                [::tmm::timer_replay::measured_scope]}]
        }

        proc _entry {subtable key} {
            variable tables
            if {![info exists tables($subtable)] || ![dict exists $tables($subtable) $key]} {
                return {}
            }
            set entry [dict get $tables($subtable) $key]
            if {[llength $entry] == 5 && [measured_scope]} {
                set now [::tmm::timer_replay::now]
                if {[_expires_at $entry 1] <= $now || [_expires_at $entry 2] <= $now} {
                    dict unset tables($subtable) $key
                    return {}
                }
            }
            return $entry
        }

        proc _expires_at {entry dimension} {
            set timestamp_index [expr {$dimension == 1 ? 4 : 3}]
            return [expr {[lindex $entry $timestamp_index] + 1000 * [lindex $entry $dimension]}]
        }

        proc get_entry {subtable key} {
            return [lindex [_entry $subtable $key] 0]
        }

        proc delete_entry {subtable key} {
            variable tables
            if {[info exists tables($subtable)] &&
                [dict exists $tables($subtable) $key]} {
                dict unset tables($subtable) $key
            }
        }

        proc delete_subtable {subtable} {
            variable tables
            unset -nocomplain tables($subtable)
        }

        proc lookup {subtable key {touch 1}} {
            variable tables
            set entry [_entry $subtable $key]
            if {$touch && [llength $entry] == 5 && [measured_scope]} {
                lset entry 4 [::tmm::timer_replay::now]
                dict set tables($subtable) $key $entry
            }
            return [lindex $entry 0]
        }

        proc duration {subtable key dimension remaining} {
            set entry [_entry $subtable $key]
            if {[llength $entry] != 5} { return "" }
            if {!$remaining} { return [lindex $entry $dimension] }
            return [expr {([_expires_at $entry $dimension] - [::tmm::timer_replay::now]) / 1000}]
        }

        proc keys {subtable args} {
            variable tables
            if {![info exists tables($subtable)]} {
                return {}
            }
            set all_keys [dict keys $tables($subtable)]
            if {[measured_scope]} {
                set live_keys {}
                foreach key $all_keys {
                    if {[_entry $subtable $key] ne ""} { lappend live_keys $key }
                }
                set all_keys $live_keys
            }
            if {[llength $args] > 0} {
                # Filter by pattern
                set pattern [lindex $args 0]
                set filtered {}
                foreach k $all_keys {
                    if {[string match $pattern $k]} {
                        lappend filtered $k
                    }
                }
                return $filtered
            }
            return $all_keys
        }

        proc incr_entry {subtable key {amount 1}} {
            variable tables
            set current [get_entry $subtable $key]
            if {$current eq ""} {
                set current 0
            }
            set new_val [expr {$current + $amount}]
            set_entry $subtable $key $new_val
            return $new_val
        }
    }

    # ── Data group / class state ──────────────────────────────────────
    #
    # Simulates iRules data groups (class command).
    # Loaded from SCF or configured manually.

    namespace eval datagroup {
        # dg_name -> {type "string|ip|integer" records {key val ...}}
        variable groups
        array set groups {}

        proc reset {} {
            variable groups
            array unset groups
        }

        proc add {name type records} {
            variable groups
            set groups($name) [list type $type records $records]
        }

        # Internal string data-group observations on BIG-IP 21.1.0.1.
        proc measured_string_group {name} {
            variable groups
            return [expr {
                $::tmm::tmos_version eq "21.1.0.1" &&
                [info exists groups($name)] &&
                [lindex $groups($name) 1] eq "string"
            }]
        }

        proc longest_prefix_value {name item} {
            variable groups
            set best_length -1
            set result ""
            foreach {key value} [lindex $groups($name) 3] {
                set length [string length $key]
                if {$length > $best_length && [string first $key $item] == 0} {
                    set best_length $length
                    set result $value
                }
            }
            return $result
        }

        proc search_prefix_value {name item} {
            variable groups
            foreach {key value} [lindex $groups($name) 3] {
                if {[string first $item $key] == 0} {
                    return $value
                }
            }
            return ""
        }

        proc ordered_record_pairs {name} {
            variable groups
            set pairs {}
            foreach {key value} [lindex $groups($name) 3] {
                lappend pairs [list $key $value]
            }
            return $pairs
        }

        proc match {name value operator args} {
            variable groups
            if {![info exists groups($name)]} {
                error "class \"$name\" not found"
            }
            set dg $groups($name)
            set type [lindex $dg 1]
            set records [lindex $dg 3]

            # An empty operator (older call form) defaults to exact equality.
            if {$operator eq ""} { set operator "equals" }
            set nocase [expr {[lsearch -exact $args "-nocase"] >= 0}]

            # -name flag: check if key matches
            set check_name 0
            set check_value 0
            if {[lsearch -exact $args "-name"] >= 0} { set check_name 1 }
            if {[lsearch -exact $args "-value"] >= 0} { set check_value 1 }
            if {!$check_name && !$check_value} { set check_name 1 }

            switch -exact -- $type {
                string {
                    return [_match_string $records $value $operator $check_name $check_value $nocase]
                }
                ip {
                    return [_match_ip $records $value]
                }
                integer {
                    return [_match_integer $records $value]
                }
                default {
                    return 0
                }
            }
        }

        proc lookup {name value} {
            variable groups
            if {![info exists groups($name)]} {
                error "class \"$name\" not found"
            }
            set dg $groups($name)
            set records [lindex $dg 3]
            # Return value for matching key
            foreach {k v} $records {
                if {$k eq $value} {
                    return $v
                }
            }
            return ""
        }

        proc names {name} {
            variable groups
            if {![info exists groups($name)]} {
                error "class \"$name\" not found"
            }
            set dg $groups($name)
            set records [lindex $dg 3]
            set result {}
            foreach {k v} $records {
                lappend result $k
            }
            return $result
        }

        proc size {name} {
            variable groups
            if {![info exists groups($name)]} {
                error "class \"$name\" not found"
            }
            set dg $groups($name)
            set records [lindex $dg 3]
            return [expr {[llength $records] / 2}]
        }

        proc _match_string {records value operator check_name check_value nocase} {
            foreach {k v} $records {
                if {$check_name && [_cmp_string $value $k $operator $nocase]} { return 1 }
                if {$check_value && [_cmp_string $value $v $operator $nocase]} { return 1 }
            }
            return 0
        }

        # Compare a subject against one data-group record per the `class match`
        # operator. On real TMM the record is the pattern and the subject is
        # tested against it: `contains`/`starts_with`/`ends_with` ask whether the
        # subject contains / begins with / ends with the record, and `equals`
        # asks for exact equality. All are literal (no glob),
        # with an optional case-insensitive fold.
        proc _cmp_string {subject record operator nocase} {
            if {$nocase} {
                set subject [string tolower $subject]
                set record [string tolower $record]
            }
            switch -exact -- $operator {
                contains {
                    return [expr {[string first $record $subject] >= 0}]
                }
                starts_with {
                    return [expr {[string first $record $subject] == 0}]
                }
                ends_with {
                    set rlen [string length $record]
                    set slen [string length $subject]
                    if {$rlen > $slen} { return 0 }
                    return [expr {[string range $subject [expr {$slen - $rlen}] end] eq $record}]
                }
                equals -
                default {
                    return [string equal $subject $record]
                }
            }
        }

        proc _match_ip {records value} {
            # IP matching is exact-value only; it does not match CIDR subnets.
            foreach {k v} $records {
                if {$k eq $value} { return 1 }
            }
            return 0
        }

        proc _match_integer {records value} {
            foreach {k v} $records {
                if {$k == $value} { return 1 }
            }
            return 0
        }
    }

    # ── DNS layer ─────────────────────────────────────────────────
    #
    # DNS message state for DNS events (DNS_REQUEST, DNS_RESPONSE).

    namespace eval dns {
        # DNS query/response message fields
        variable qname      ""      ;# query name (FQDN)
        variable qtype      "A"     ;# query type (A, AAAA, CNAME, MX, etc.)
        variable qclass     "IN"    ;# query class
        variable rcode      0       ;# response code (0=NOERROR, 3=NXDOMAIN, etc.)
        variable opcode     0       ;# operation code (0=QUERY, 1=IQUERY, etc.)
        variable id         0       ;# DNS message ID
        variable aa         0       ;# authoritative answer flag
        variable tc         0       ;# truncation flag
        variable rd         1       ;# recursion desired flag
        variable ra         0       ;# recursion available flag
        variable cd         0       ;# checking disabled flag
        variable ad         0       ;# authenticated data flag

        # Answer section: list of {name type class ttl rdata}
        variable answers    {}
        # Authority section
        variable authority  {}
        # Additional section
        variable additional {}

        # Whether a DNS response has been sent
        variable response_sent 0

        proc reset {} {
            variable qname      ""
            variable qtype      "A"
            variable qclass     "IN"
            variable rcode      0
            variable opcode     0
            variable id         0
            variable aa         0
            variable tc         0
            variable rd         1
            variable ra         0
            variable cd         0
            variable ad         0
            variable answers    {}
            variable authority  {}
            variable additional {}
            variable response_sent 0
        }

        proc configure {args} {
            foreach {key val} $args {
                set varname [string trimleft $key -]
                variable $varname
                set $varname $val
            }
        }
    }

    # ── Persistence state ─────────────────────────────────────────────

    namespace eval persist {
        variable mode       ""  ;# cookie, source_addr, ssl, universal, hash, etc.
        variable uie        ""  ;# universal inspect entry
        variable cookie_name ""
        variable entries    {}  ;# dict: key -> pool_member

        proc reset {} {
            variable mode       ""
            variable uie        ""
            variable cookie_name ""
            variable entries    {}
        }

        proc add {key pool_member} {
            variable entries
            dict set entries $key $pool_member
        }

        proc lookup_entry {key} {
            variable entries
            if {[dict exists $entries $key]} {
                return [dict get $entries $key]
            }
            return ""
        }
    }

    # ── iRule variables ───────────────────────────────────────────────
    #
    # Connection-scoped and static:: variables are managed here.
    # The orchestrator manages variable scope lifecycle.

    namespace eval vars {
        # static:: variables (persist across all connections)
        variable statics
        array set statics {}

        # Connection-scoped variables (persist across events within
        # a single connection, reset between connections)
        variable connection_vars
        array set connection_vars {}

        proc reset_connection {} {
            variable connection_vars
            array unset connection_vars
        }

        proc reset_all {} {
            variable statics
            variable connection_vars
            array unset statics
            array unset connection_vars
        }
    }

    # ── Event control ─────────────────────────────────────────────────
    #
    # Tracks event disable/enable state and after scheduling.

    namespace eval event_ctl {
        # event_name -> 0|1 (disabled/enabled)
        variable disabled
        array set disabled {}

        # Pending after callbacks: id -> {delay_ms script}
        variable after_queue {}
        variable after_id_counter 0

        proc reset {} {
            variable disabled
            variable after_queue
            variable after_id_counter
            array unset disabled
            set after_queue {}
            set after_id_counter 0
        }

        proc disable {event_name} {
            variable disabled
            set disabled($event_name) 1
        }

        proc enable {event_name} {
            variable disabled
            if {[info exists disabled($event_name)]} {
                unset disabled($event_name)
            }
        }

        proc is_disabled {event_name} {
            variable disabled
            return [info exists disabled($event_name)]
        }

        proc schedule_after {delay_ms script} {
            variable after_queue
            variable after_id_counter
            incr after_id_counter
            set id "after#$after_id_counter"
            lappend after_queue [list $id $delay_ms $script]
            return $id
        }

        proc cancel_after {id} {
            variable after_queue
            set new_queue {}
            foreach entry $after_queue {
                if {[lindex $entry 0] ne $id} {
                    lappend new_queue $entry
                }
            }
            set after_queue $new_queue
        }
    }

    # ── Log capture ───────────────────────────────────────────────────
    #
    # Captures log messages for assertion checking.

    namespace eval log_capture {
        variable entries {}

        proc reset {} {
            variable entries {}
        }

        proc add {facility level message} {
            variable entries
            lappend entries [list $facility $level $message [::tcl::clock::clicks -milliseconds]]
        }

        proc get {args} {
            variable entries
            if {[llength $args] == 0} {
                return $entries
            }
            # Filter by level
            set level [lindex $args 0]
            set filtered {}
            foreach entry $entries {
                if {[lindex $entry 1] eq $level} {
                    lappend filtered $entry
                }
            }
            return $filtered
        }

        proc count {} {
            variable entries
            return [llength $entries]
        }
    }

    # ── Master reset ──────────────────────────────────────────────────

    proc reset_connection_state {} {
        # Reset per-connection state (between test connections).
        # Does NOT reset ::static:: variables (they persist across connections,
        # just like on real TMM where RULE_INIT fires once per device load).
        connection::reset
        tls::reset
        http::reset
        http2::reset
        dns::reset
        lb::reset
        persist::reset
        vars::reset_connection
        if {[info exists ::itest::_handler_counter]} {
            ::itest::reset_connection_script
        }
        event_ctl::reset
        log_capture::reset
    }

    proc reset_request_state {} {
        # Reset per-request state (between HTTP transactions)
        http::reset_request
        http::reset_response
        lb::reset
    }

    proc reset_all {} {
        # Full reset including persistent state and static:: variables
        reset_connection_state
        table::reset
        datagroup::reset
        lb::reset_all
        vars::reset_all
        reset_statics
    }

    proc reset_statics {} {
        # Clear all static:: variables (for full test reset)
        foreach var [::info vars ::static::*] {
            catch { unset $var }
        }
    }
}

# ── static:: namespace ────────────────────────────────────────────
#
# iRules use `set static::varname value` to set variables that persist
# across all connections (RULE_INIT fires once per device load).
# We provide the namespace so these variables resolve normally.

namespace eval ::static {}
