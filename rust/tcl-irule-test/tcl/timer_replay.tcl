# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later

# Deterministic, explicit virtual-time replay for the measured S5 one-shot.

namespace eval ::tmm::timer_replay {
    variable now_ms 0
    variable sequence 0
    variable id_counter 0
    variable connection_generation 0
    variable dispatching 0
    variable callback_side ""

    proc measured_scope {} {
        if {![info exists ::tmm::tmos_version] || $::tmm::tmos_version ne "21.1.0.1" ||
            ![info exists ::orch::config(profiles)]} {
            return 0
        }
        set profiles [lsort [string toupper $::orch::config(profiles)]]
        return [expr {$profiles eq {HTTP TCP}}]
    }

    proc is_dispatching {} {
        variable dispatching
        return $dispatching
    }

    proc now {} {
        variable now_ms
        return $now_ms
    }

    proc _after {args} {
        if {[catch {uplevel 1 {::tmm::_orig_info level 0}} frame]} { set frame "" }
        if {[string match "::_irh_*" [lindex $frame 0]] && [::tmm::timer_replay::measured_scope]} {
            return [uplevel 1 [linsert $args 0 ::itest::cmd::cmd_after]]
        }
        if {[llength [::tmm::_orig_info commands ::tmm::_orig_after]]} {
            return [uplevel 1 [linsert $args 0 ::tmm::_orig_after]]
        }
        return [uplevel 1 [linsert $args 0 ::itest::cmd::cmd_after]]
    }

    proc generation {} {
        variable connection_generation
        return $connection_generation
    }

    proc reset_connection {} {
        variable connection_generation
        incr connection_generation
        ::state::event_ctl::_reset_values
    }

    proc schedule {delay_ms script} {
        variable now_ms
        variable sequence
        variable id_counter
        variable connection_generation
        variable callback_side
        if {![string is integer -strict $delay_ms] || $delay_ms <= 0} {
            error "measured timer replay requires a positive integer delay"
        }
        incr id_counter
        incr sequence
        set id "after#$id_counter"
        set deadline [expr {$now_ms + $delay_ms}]
        set rule [::itest::profiler::rule]
        set event $::itest::current_event
        set priority $::itest::current_priority
        set side clientside
        set entry [list $id $deadline $sequence $script $connection_generation $rule $event $priority $side]
        lappend ::state::event_ctl::after_queue $entry
        set callback_side $side
        return $id
    }

    proc cancel {id} {
        set kept [list]
        foreach entry $::state::event_ctl::after_queue {
            if {[lindex $entry 0] ne $id} { lappend kept $entry }
        }
        set ::state::event_ctl::after_queue $kept
        return
    }

    proc pending_info {} {
        # Only an empty result after cancellation is part of the measured case.
        if {[llength $::state::event_ctl::after_queue] == 0} { return "" }
        set ids [list]
        foreach entry $::state::event_ctl::after_queue {
            lappend ids [lindex $entry 0]
        }
        return [join $ids " "]
    }

    proc _dispatch {entry} {
        variable dispatching
        variable callback_side
        set old_event $::itest::current_event
        set old_priority $::itest::current_priority
        set old_rule [::itest::profiler::rule]
        set old_dispatching $dispatching
        set old_side $callback_side
        set ::itest::current_event [lindex $entry 6]
        set ::itest::current_priority [lindex $entry 7]
        set ::itest::profiler::ctx(rule) [lindex $entry 5]
        set dispatching 1
        set callback_side [lindex $entry 8]
        set code [catch {
            ::itest::eval_connection_script [lindex $entry 3]
        } result]
        if {$code == 1} {
            set error_info $::errorInfo
            set error_code $::errorCode
        }
        set ::itest::current_event $old_event
        set ::itest::current_priority $old_priority
        set ::itest::profiler::ctx(rule) $old_rule
        set dispatching $old_dispatching
        set callback_side $old_side
        if {$code == 1} {
            error $result $error_info $error_code
        }
        if {$code != 0} { return -code $code $result }
        return $result
    }

    proc step {delta_ms} {
        variable now_ms
        variable sequence
        if {![measured_scope]} {
            error "virtual timer replay is available only for BIG-IP 21.1.0.1 with TCP and HTTP profiles"
        }
        if {![string is integer -strict $delta_ms] || $delta_ms < 0} {
            error "virtual timer step must be a non-negative integer"
        }
        incr now_ms $delta_ms
        set cutoff $sequence
        set dispatched 0
        while {$dispatched < 100} {
            set selected {}
            foreach entry $::state::event_ctl::after_queue {
                if {[lindex $entry 1] > $now_ms || [lindex $entry 2] > $cutoff} { continue }
                if {$selected eq "" || [lindex $entry 1] < [lindex $selected 1] ||
                    ([lindex $entry 1] == [lindex $selected 1] && [lindex $entry 2] < [lindex $selected 2])} {
                    set selected $entry
                }
            }
            if {$selected eq ""} { break }
            set kept [list]
            foreach entry $::state::event_ctl::after_queue {
                if {[lindex $entry 0] ne [lindex $selected 0]} { lappend kept $entry }
            }
            set ::state::event_ctl::after_queue $kept
            _dispatch $selected
            incr dispatched
        }
        return $dispatched
    }

    proc install_after {} {
        if {[llength [::tmm::_orig_info commands ::after]]} {
            if {![llength [::tmm::_orig_info commands ::tmm::_orig_after]]} {
                ::tmm::_orig_rename ::after ::tmm::_orig_after
            }
        }
        ::tmm::_orig_rename ::tmm::timer_replay::_after ::after
    }

    proc uninstall_after {} {
        if {[llength [::tmm::_orig_info commands ::tmm::_orig_after]] &&
            [llength [::tmm::_orig_info commands ::after]]} {
            ::tmm::_orig_rename ::after ::tmm::timer_replay::_after
        }
    }
}

# Keep the existing event-control queue as the timer store, and advance its
# connection generation whenever the orchestrator resets that queue.
# The reset implementation must stay in event_ctl so its variable bindings
# refer to the queue and disabled events owned by that namespace.
::rename ::state::event_ctl::reset ::state::event_ctl::_reset_values
proc ::state::event_ctl::reset {} {
    ::tmm::timer_replay::reset_connection
}

namespace eval ::orch {}
proc ::orch::step_time {delta_ms} {
    ::tmm::timer_replay::step $delta_ms
}
