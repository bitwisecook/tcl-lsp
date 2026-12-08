# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later

# Measured BIG-IP 21.1 regex command differences used by iRule handlers.
# This helper is loaded by tmm_shim.tcl before the shim hides `rename`.

namespace eval ::tmm::regex_compat {
    proc _measured_release {} {
        variable ::tmm::tmos_version
        return [string equal $tmos_version "21.1.0.1"]
    }

    # Ask Tcl's regex compiler for its parsed property list. This avoids
    # guessing from pattern spelling and preserves the native dialect parser.
    proc _has_backreference {pattern} {
        if {[catch {::tmm::_orig_regexp -about -- $pattern ""} about]} {
            return 0
        }
        return [expr {[::tmm::_orig_lsearch -exact [lindex $about 1] REG_UBACKREF] >= 0}]
    }

    proc _backreference_error {} {
        error "couldn't compile regular expression pattern: invalid backreference number"
    }

    proc _regexp_needs_subject {args} {
        set about 0
        set positional 0
        set i 0
        set n [llength $args]
        while {$i < $n} {
            set word [lindex $args $i]
            if {$word eq "--"} {
                incr i
                incr positional [expr {$n - $i}]
                break
            }
            if {$word eq "-about"} {
                set about 1
            }
            if {$word eq "-start"} {
                incr i
            } elseif {[string match "-*" $word]} {
                # regexp switches are all flags except -start. Unknown
                # options are left to the native command for its own error.
            } else {
                incr positional
            }
            incr i
        }
        return [expr {$about && $positional == 1}]
    }

    proc _switch_regex_patterns {args} {
        set subject_index -1
        set option_index 0
        set regexp 0
        set nocase 0
        set n [llength $args]
        while {$option_index < $n} {
            set word [lindex $args $option_index]
            if {$word eq "--"} {
                set subject_index [expr {$option_index + 1}]
                break
            }
            if {$word eq "-regexp"} { set regexp 1 }
            if {$word eq "-nocase"} { set nocase 1 }
            if {[lsearch -exact {-exact -glob -regexp -nocase} $word] >= 0} {
                incr option_index
                continue
            }
            if {[lsearch -exact {-matchvar -indexvar} $word] >= 0} {
                incr option_index 2
                continue
            }
            set subject_index $option_index
            break
        }
        if {$subject_index < 0 || $subject_index >= $n} {
            return [list 0 $regexp $nocase [list]]
        }
        set rest [lrange $args [expr {$subject_index + 1}] end]
        if {[llength $rest] == 1} {
            set clauses [lindex $rest 0]
        } else {
            set clauses $rest
        }
        set patterns [list]
        foreach {pattern body} $clauses {
            if {$pattern ne "-"} { lappend patterns $pattern }
        }
        return [list 1 $regexp $nocase $patterns]
    }

    proc _regexp {args} {
        if {[catch {uplevel 1 {::tmm::_orig_info level 0}} frame]} { set frame "" }
        if {[::tmm::regex_compat::_measured_release] && [string match "::_irh_*" [lindex $frame 0]] && [eval [linsert $args 0 ::tmm::regex_compat::_regexp_needs_subject]]} {
            error "wrong # args: regexp -about requires a subject"
        }
        return [uplevel 1 [linsert $args 0 ::tmm::_orig_regexp]]
    }

    proc _lsearch {args} {
        if {[catch {uplevel 1 {::tmm::_orig_info level 0}} frame]} { set frame "" }
        if {[::tmm::regex_compat::_measured_release] && [string match "::_irh_*" [lindex $frame 0]]} {
            set option_words [lrange $args 0 end-2]
            set regexp [expr {[lsearch -exact $option_words -regexp] >= 0}]
            set nocase [expr {[lsearch -exact $option_words -nocase] >= 0}]
            if {$regexp && $nocase} {
                error {invalid switch: "-nocase"}
            }
            if {$regexp && [llength $args] >= 2 && [::tmm::regex_compat::_has_backreference [lindex $args end]]} {
                ::tmm::regex_compat::_backreference_error
            }
        }
        return [uplevel 1 [linsert $args 0 ::tmm::_orig_lsearch]]
    }

    proc _switch {args} {
        if {[catch {uplevel 1 {::tmm::_orig_info level 0}} frame]} { set frame "" }
        if {[::tmm::regex_compat::_measured_release] && [string match "::_irh_*" [lindex $frame 0]]} {
            set parsed [eval [linsert $args 0 ::tmm::regex_compat::_switch_regex_patterns]]
            set regexp [lindex $parsed 1]
            set nocase [lindex $parsed 2]
            if {$regexp && $nocase} {
                error {invalid switch: "-nocase"}
            }
            if {$regexp} {
                if {[lindex $parsed 0]} {
                    foreach pattern [lindex $parsed 3] {
                        if {[::tmm::regex_compat::_has_backreference $pattern]} {
                            ::tmm::regex_compat::_backreference_error
                        }
                    }
                }
            }
        }
        return [uplevel 1 [linsert $args 0 ::tmm::_orig_switch]]
    }

    proc install {} {
        foreach command {regexp lsearch switch} {
            if {[llength [::tmm::_orig_info commands ::$command]]} {
                if {![llength [::tmm::_orig_info commands ::tmm::_orig_$command]]} {
                    ::tmm::_orig_rename ::$command ::tmm::_orig_$command
                }
                if {[llength [::tmm::_orig_info commands ::$command]]} {
                    catch {::tmm::_orig_rename ::tmm::regex_compat::_blocked_$command {}}
                    ::tmm::_orig_rename ::$command ::tmm::regex_compat::_blocked_$command
                }
                ::tmm::_orig_rename ::tmm::regex_compat::_$command ::$command
            }
        }
    }

    proc uninstall {} {
        foreach command {regexp lsearch switch} {
            if {[llength [::tmm::_orig_info commands ::tmm::_orig_$command]] &&
                [llength [::tmm::_orig_info commands ::$command]]} {
                ::tmm::_orig_rename ::$command ::tmm::regex_compat::_$command
            }
        }
    }
}
