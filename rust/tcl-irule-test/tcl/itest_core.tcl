# itest_core.tcl -- iRule loader and event firer
#
# Parses `when EVENT ?priority N? { body }` blocks from iRule source
# and registers them as procs that the event orchestrator can call.
#
# This is sourced by both runner.tcl (Python subprocess bridge) and
# orchestrator.tcl (pure-Tcl usage) to avoid duplicating the core
# iRule loading and event dispatch logic.
#
# Depends on: ::state::event_ctl (from state_layers.tcl)
#
# Boundary contract: this embedded Tcl runtime is deliberately
# self-hosted and cannot call Rust. Its `when` header recognition is a narrow
# loader carve-out; Rust consumers must use `tcl-irules::when_blocks`.
# `rust/tcl-irule-test/src/embedded.rs::itest_core_when_loader_contract` is the
# drift gate: it requires this declaration and the loader's header grammar.
#
# Copyright (c) 2024 tcl-lsp contributors.  MIT licence.

namespace eval ::itest {

    # event_name -> list of {priority body}
    variable event_handlers
    if {![info exists event_handlers]} {
        array set event_handlers {}
    }

    # List of events actually fired (for fluent assertions)
    variable fired_events [list]

    # Counter for unique handler proc names
    variable _handler_counter 0

    proc load_irule {source} {
        variable event_handlers

        # Preprocess: rewrite TMM custom operators (contains, starts_with,
        # etc.) in expression contexts so standard Tcl can evaluate them.
        set source [::tmm::expr_ops::rewrite_irule_source $source]

        # Parse when blocks from the source
        # Pattern: when EVENT_NAME ?priority N? ?timing on|off? { body }
        set remaining $source
        while {[regexp -indices {(?:^|\n)\s*when\s+([A-Z_][A-Z0-9_]*)} $remaining match event_match]} {
            set event_start [lindex $event_match 0]
            set event_end [lindex $event_match 1]
            set event_name [string range $remaining $event_start $event_end]

            # Advance past event name
            set after_event [expr {[lindex $match 1] + 1}]
            set rest [string range $remaining $after_event end]

            # Parse optional priority and timing
            set priority 500
            set rest [string trimleft $rest]
            if {[regexp {^priority\s+(\d+)\s*} $rest pmatch pval]} {
                set priority $pval
                set rest [string range $rest [string length $pmatch] end]
            }
            set rest [string trimleft $rest]
            if {[regexp {^timing\s+(?:on|off|enable|disable)\s*} $rest tmatch]} {
                set rest [string range $rest [string length $tmatch] end]
            }

            # Find the body (brace-balanced)
            set rest [string trimleft $rest]
            if {[string index $rest 0] eq "\{"} {
                set depth 1
                set pos 1
                set rlen [string length $rest]
                while {$pos < $rlen && $depth > 0} {
                    set ch [string index $rest $pos]
                    if {$ch eq "\{"} { incr depth }
                    if {$ch eq "\}"} { incr depth -1 }
                    if {$ch eq "\\"} { incr pos }
                    incr pos
                }
                set body [string range $rest 1 [expr {$pos - 2}]]

                # Abstain on a body that is not a complete script rather than
                # registering a handler invented from invalid source. The
                # brace scan above is quote-blind, exactly as Tcl's own is, so
                # a close-brace inside a quoted word ends the body early and
                # leaves a malformed fragment behind. The canonical Rust walker
                # (tcl_irules::when_blocks) reports no block for such a source,
                # and this boundary must agree.
                #
                # This check is explicit because proc cannot supply it: Tcl
                # compiles a procedure body when the procedure is *called*, so
                # defining a proc with a malformed body succeeds and raises
                # only on the first fire (verified on tclsh 8.6.18 and 9.0.4).
                # Relying on a definition-time failure would be relying on a
                # divergence.
                #
                # NB: keep braces balanced in comments in this file - Tcl
                # counts them when scanning the enclosing namespace body.
                if {![info complete $body]} {
                    error "incomplete handler body for event \"$event_name\""
                }

                # Register the handler
                if {![info exists event_handlers($event_name)]} {
                    set event_handlers($event_name) [list]
                }
                # Create a proc for this handler in the global namespace
                # so that variable resolution matches real TMM behavior
                # (e.g. set static::counter resolves to ::static::counter).
                # The _irh_ prefix is hidden from [info commands] and
                # [info procs] by the TMM shim filters.
                variable _handler_counter
                incr _handler_counter
                set proc_name "::_irh_${event_name}_${priority}_${_handler_counter}"
                proc $proc_name {} $body

                lappend event_handlers($event_name) [list $priority $proc_name]

                set remaining [string range $rest $pos end]
            } else {
                # No body found, skip
                set remaining $rest
            }
        }
    }

    proc measured_connection_script {} {
        if {![info exists ::tmm::tmos_version] || $::tmm::tmos_version ne "21.1.0.1" ||
            ![info exists ::orch::config(profiles)]} {
            return 0
        }
        set profiles [lsort [string toupper $::orch::config(profiles)]]
        return [expr {$profiles eq {HTTP TCP} || $profiles eq {HTTP ONECONNECT TCP}}]
    }

    namespace eval connection_scope {}

    proc reset_connection_script {} {
        foreach variable [::info vars ::itest::connection_scope::*] {
            unset $variable
        }
        foreach scope [namespace children ::itest::connection_scope] {
            namespace delete $scope
        }
    }

    proc _bind_connection_variables {scope} {
        foreach backing [::info vars ${scope}::*] {
            set name [::tmm::_orig_namespace tail $backing]
            uplevel 1 [list upvar #0 $backing $name]
        }
    }

    proc _save_connection_variables {scope} {
        foreach name [uplevel 1 {::tmm::_orig_info locals}] {
            # The global evaluation proc owns these bookkeeping names.
            if {[string match __itest_frame_* $name]} continue
            set backing "${scope}::$name"
            if {[uplevel 1 [list array exists $name]]} {
                array set $backing [uplevel 1 [list array get $name]]
            } elseif {[uplevel 1 [list info exists $name]]} {
                set $backing [uplevel 1 [list set $name]]
            }
        }
    }

    proc eval_connection_script {script {scope ::itest::connection_scope}} {
        ::_irh_connection_script $script $scope
    }

    proc fire_event {event_name {scope ""}} {
        variable event_handlers
        variable current_event
        variable current_priority
        variable fired_events

        set current_event $event_name

        set measured_tcp_data [expr {($event_name eq "CLIENT_DATA" || $event_name eq "SERVER_DATA") &&
            [::state::connection::measured_tcp]}]
        if {$measured_tcp_data} {
            set tcp_side [::state::connection::tcp_side $event_name]
            set tcp_generation [set ::state::connection::tcp_collect_${tcp_side}_generation]
        }

        # Track that this event was actually fired
        lappend fired_events $event_name

        # Check if event is disabled
        if {[::state::event_ctl::is_disabled $event_name]} {
            return [list fired 0 reason "disabled"]
        }

        if {![info exists event_handlers($event_name)]} {
            return [list fired 0 reason "no_handler"]
        }

        # Sort handlers by priority (lowest first)
        set handlers $event_handlers($event_name)
        set sorted [lsort -index 0 -integer $handlers]

        # Profiler hooks (no-op unless enabled): bracket the event and each
        # rule handler so the occurrence stream mirrors the iRule timing
        # hierarchy (event -> rule -> commands).
        ::itest::profiler::emit RP_EVENT_ENTRY $event_name
        set results [list]
        foreach handler $sorted {
            set priority [lindex $handler 0]
            set proc_name [lindex $handler 1]
            set current_priority $priority

            ::itest::profiler::emit RP_RULE_ENTRY [::itest::profiler::rule]
            if {$event_name ne "RULE_INIT" && ($scope ne "" || [measured_connection_script])} {
                set frame $scope
                if {$frame eq ""} { set frame ::itest::connection_scope }
                set code [catch {
                    eval_connection_script [::tmm::_orig_info body $proc_name] $frame
                } result]
            } else {
                set code [catch {$proc_name} result]
            }
            if {$code == 1} {
                set handler_error_info $::errorInfo
                set handler_error_code $::errorCode
            }
            ::itest::profiler::emit RP_RULE_EXIT [::itest::profiler::rule]
            if {$code == 1} {
                # Error -- single entry with error info
                lappend results [list priority $priority code $code error $result errorInfo $handler_error_info]
                if {$handler_error_code eq {TMM HTTP_COLLECT ERR_ARG} &&
                    [::state::http::measured_collection]} {
                    set ::state::connection::state closing
                    break
                }
            } else {
                lappend results [list priority $priority code $code result $result]
            }
        }
        ::itest::profiler::emit RP_EVENT_EXIT $event_name

        if {$measured_tcp_data} {
            if {[set ::state::connection::tcp_collect_$tcp_side] &&
                [set ::state::connection::tcp_collect_${tcp_side}_generation] == $tcp_generation} {
                ::itest::cmd::_release_tcp_payload $tcp_side
            }
        }

        return [list fired 1 handlers $results]
    }

    # Return list of events that were actually fired (not just registered)
    proc get_fired_events {} {
        variable fired_events
        return $fired_events
    }

    proc clear_irule {} {
        variable event_handlers
        variable fired_events
        # Remove handler procs
        foreach event [array names event_handlers] {
            foreach handler $event_handlers($event) {
                set proc_name [lindex $handler 1]
                catch { ::tmm::_orig_rename $proc_name {} }
            }
        }
        array unset event_handlers
        set fired_events [list]
    }

    proc registered_events {} {
        variable event_handlers
        return [array names event_handlers]
    }
}

# Keep the user frame in the global namespace, matching the stock handler.
# Existing connection variables are live links, including writes and unsets.
# Save new locals even when the handler raises an error or returns early.
proc ::_irh_connection_script {__itest_frame_script __itest_frame_scope} {
    ::itest::_bind_connection_variables $__itest_frame_scope
    set __itest_frame_code [catch $__itest_frame_script __itest_frame_result]
    if {$__itest_frame_code == 1} {
        set __itest_frame_error_info $::errorInfo
        set __itest_frame_error_code $::errorCode
    }
    ::itest::_save_connection_variables $__itest_frame_scope
    if {$__itest_frame_code == 0 || $__itest_frame_code == 2} {
        return $__itest_frame_result
    }
    if {$__itest_frame_code == 1} {
        return -code error -errorinfo $__itest_frame_error_info \
            -errorcode $__itest_frame_error_code $__itest_frame_result
    }
    return -code $__itest_frame_code $__itest_frame_result
}
