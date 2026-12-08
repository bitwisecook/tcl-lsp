# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# SessionDB state for the iRule test framework.

namespace eval ::state::table {
    proc reset {} {
        variable live {0}
        variable dag {}
        variable hash_command {::state::table::_test_hash}
        variable group traffic-group-1
        variable policies {}
        variable primary {}
        variable mirrors {}
        variable peer {}
        variable extra_ms 0
        variable clock_origin [_replay_clock]
        variable revision 0
    }

    proc live_ids {} {
        variable live
        return $live
    }

    proc scope {name} {
        variable group
        set group $name
    }

    proc _replay_clock {} {
        if {[info exists ::tmm::timer_replay::now_ms]} {
            return [::tmm::timer_replay::now]
        }
        return 0
    }

    proc _now_ms {} {
        variable clock_origin
        variable extra_ms
        return [expr {[_replay_clock] - $clock_origin + $extra_ms}]
    }

    reset

    proc advance {seconds} {
        variable extra_ms
        if {![string is integer -strict $seconds] || $seconds < 0} {
            error "SessionDB time must advance by a non-negative number of seconds"
        }
        incr extra_ms [expr {1000 * $seconds}]
    }

    # The test hash is a stable fallback. A topology fixture may supply its
    # own low-32-bit hash over the placement bytes.
    proc _test_hash {bytes} {
        binary scan $bytes c* octets
        set hash 2166136261
        foreach octet $octets {
            set hash [expr {(($hash ^ ($octet & 255)) * 16777619) & 0xffffffff}]
        }
        return $hash
    }

    proc hash_command {prefix} {
        variable primary
        variable peer
        variable hash_command
        if {$primary ne "" || $peer ne ""} {
            error "configure the SessionDB hash before inserting entries"
        }
        if {[llength $prefix] == 0} { error "SessionDB hash command must not be empty" }
        set hash_command $prefix
    }

    proc _placement_hash {subtable key} {
        variable hash_command
        set input $key
        if {[llength $subtable]} { set input [lindex $subtable 0] }
        set bytes [encoding convertto utf-8 $input]
        set hash [eval $hash_command [list $bytes]]
        return [expr {$hash & 0xffffffff}]
    }

    proc _owner {hash ids map} {
        if {[llength $ids] == 0} { return "" }
        if {$map eq ""} {
            return [lindex $ids [expr {$hash % [llength $ids]}]]
        }
        lassign $map mask buckets lanes
        set hash [expr {$hash & $mask}]
        set bucket [expr {(($hash >> 10) & 0xffff) % [llength $buckets]}]
        lassign [lindex $buckets $bucket] blade first count
        set lane [expr {$first + (($hash & 0x3ff) % $count)}]
        return [dict get $lanes [list $blade $lane]]
    }

    # An empty map selects modulo. A decoded DAG map must cover every
    # reachable lane and refer only to live TMM IDs.
    proc _check_dag {map ids} {
        if {$map eq ""} { return }
        lassign $map mask buckets lanes
        if {[llength $map] != 3 || [llength $buckets] == 0 ||
            ![string is integer -strict $mask] || $mask < 0 || $mask > 0xffffffff} {
            error "SessionDB DAG requires a 32-bit mask, buckets and a lane map"
        }
        foreach bucket $buckets {
            lassign $bucket blade first count
            if {[llength $bucket] != 3 ||
                ![string is integer -strict $first] || $first < 0 ||
                ![string is integer -strict $count] || $count < 1} {
                error "invalid SessionDB DAG bucket \"$bucket\""
            }
            for {set offset 0} {$offset < $count && $offset < 1024} {incr offset} {
                set lane [list $blade [expr {$first + $offset}]]
                if {![dict exists $lanes $lane] ||
                    [lsearch -exact $ids [dict get $lanes $lane]] < 0} {
                    error "SessionDB DAG lane \"$lane\" must map to a live TMM"
                }
            }
        }
    }

    proc owner {subtable key} {
        variable live
        variable dag
        if {[llength $live] == 0} { return "" }
        return [_owner [_placement_hash $subtable $key] $live $dag]
    }

    proc _mirror_id {id owner ids} {
        variable policies
        set scope [lindex $id 0]
        if {[llength $ids] < 2 || ![dict exists $policies $scope]} { return "" }
        lassign [dict get $policies $scope] mode replicas
        if {$mode ne "cluster" && $mode ne "both"} { return "" }
        if {$replicas ne ""} {
            if {![dict exists $replicas $owner]} { return "" }
            set dst [dict get $replicas $owner]
            if {[lsearch -exact $ids $dst] < 0} { return "" }
            return $dst
        }
        set i [lsearch -exact $ids $owner]
        return [lindex $ids [expr {($i + 1) % [llength $ids]}]]
    }

    proc _peer_enabled {scope} {
        variable policies
        if {![dict exists $policies $scope]} { return 0 }
        set mode [lindex [dict get $policies $scope] 0]
        return [expr {$mode eq "peer" || $mode eq "both"}]
    }

    # Record fields are value, idle timeout, lifetime, last access, creation
    # time, placement hash and revision. -1 means indefinite.
    proc _expired {record} {
        set now [_now_ms]
        lassign $record value timeout lifetime accessed created
        return [expr {($timeout >= 0 && $now - $accessed >= 1000 * $timeout) ||
                      ($lifetime >= 0 && $now - $created >= 1000 * $lifetime)}]
    }

    proc _install {id record owner ids primaries replicas} {
        upvar 1 $primaries primary $replicas mirrors
        dict set primary [list $owner $id] $record
        set mirror [_mirror_id $id $owner $ids]
        if {$mirror ne ""} { dict set mirrors [list $mirror $id] $record }
    }

    proc _survivors {ids} {
        variable primary
        variable mirrors
        set survivors {}
        foreach store [list $primary $mirrors] {
            dict for {slot record} $store {
                lassign $slot holder id
                if {[lsearch -exact $ids $holder] >= 0 &&
                    (![dict exists $survivors $id] ||
                     [lindex $record 6] > [lindex [dict get $survivors $id] 6])} {
                    dict set survivors $id $record
                }
            }
        }
        return $survivors
    }

    proc _place {records ids map primaries replicas} {
        upvar 1 $primaries primary $replicas mirrors
        dict for {id record} $records {
            if {![_expired $record]} {
                set owner [_owner [lindex $record 5] $ids $map]
                if {$owner ne ""} { _install $id $record $owner $ids primary mirrors }
            }
        }
    }

    proc membership {ids map} {
        variable live
        variable dag
        variable primary
        variable mirrors
        set ids [lsort -integer -unique $ids]
        _check_dag $map $ids
        set next_primary {}
        set next_mirrors {}
        _place [_survivors $ids] $ids $map next_primary next_mirrors
        set live $ids
        set dag $map
        set primary $next_primary
        set mirrors $next_mirrors
    }

    proc placement {map} {
        variable live
        membership $live $map
    }

    proc mirror_policy {mode replicas} {
        variable group
        variable policies
        variable primary
        variable peer
        variable live
        variable dag
        if {[lsearch -exact {none cluster peer both} $mode] < 0} {
            error "SessionDB mirror policy must be none, cluster, peer, or both"
        }
        if {$replicas ne "" && $mode ne "cluster" && $mode ne "both"} {
            error "a SessionDB mirror map requires cluster mirroring"
        }
        dict for {owner replica} $replicas {
            if {$owner eq $replica || [lsearch -exact $live $owner] < 0 ||
                [lsearch -exact $live $replica] < 0} {
                error "SessionDB mirror map must link two distinct live TMMs"
            }
        }
        set had_peer [_peer_enabled $group]
        dict set policies $group [list $mode $replicas]
        membership $live $dag
        if {![_peer_enabled $group]} {
            foreach id [dict keys $peer] {
                if {[lindex $id 0] eq $group} { dict unset peer $id }
            }
        } elseif {!$had_peer} {
            dict for {slot record} $primary {
                set id [lindex $slot 1]
                if {[lindex $id 0] eq $group} { dict set peer $id $record }
            }
        }
    }

    # Promote the standby copy of one traffic group into the current live
    # topology. Other groups retain their active and standby stores.
    proc failover {} {
        variable group
        variable peer
        variable live
        variable dag
        variable primary
        variable mirrors
        if {![_peer_enabled $group]} { error "SessionDB peer mirroring is disabled for $group" }
        if {[llength $live] == 0} { error "SessionDB failover requires a live target topology" }
        set next_primary $primary
        set next_mirrors $mirrors
        foreach slot [dict keys $primary] {
            if {[lindex [lindex $slot 1] 0] eq $group} { dict unset next_primary $slot }
        }
        foreach slot [dict keys $mirrors] {
            if {[lindex [lindex $slot 1] 0] eq $group} { dict unset next_mirrors $slot }
        }
        set records {}
        dict for {id record} $peer {
            if {[lindex $id 0] eq $group} { dict set records $id $record }
        }
        _place $records $live $dag next_primary next_mirrors
        set primary $next_primary
        set mirrors $next_mirrors
    }

    proc _put {id record owner} {
        variable live
        variable primary
        variable mirrors
        variable peer
        variable revision
        lset record 6 [incr revision]
        _install $id $record $owner $live primary mirrors
        if {[_peer_enabled [lindex $id 0]]} { dict set peer $id $record }
    }

    proc _remove {id owner} {
        variable live
        variable primary
        variable mirrors
        variable peer
        dict unset primary [list $owner $id]
        set mirror [_mirror_id $id $owner $live]
        if {$mirror ne ""} { dict unset mirrors [list $mirror $id] }
        dict unset peer $id
    }

    proc _get {id owner} {
        variable primary
        set slot [list $owner $id]
        if {![dict exists $primary $slot]} { return "" }
        set record [dict get $primary $slot]
        if {[_expired $record]} {
            _remove $id $owner
            return ""
        }
        return $record
    }

    proc _touch {record} {
        set now [_now_ms]
        lset record 3 $now
        return $record
    }

    proc _duration {value} {
        if {$value eq "indef" || $value eq "indefinite"} { return -1 }
        if {![string is integer -strict $value] || $value < -1} {
            error "invalid table duration \"$value\""
        }
        return [expr {wide($value)}]
    }

    proc _new_record {hash} {
        set now [_now_ms]
        return [list "" 180 -1 $now $now $hash 0]
    }

    proc _keys {subtable flags pattern} {
        variable group
        variable primary
        set found {}
        foreach slot [dict keys $primary] {
            lassign $slot owner id
            lassign $id scope name key
            if {$scope ne $group || $name ne $subtable || ![string match $pattern $key]} { continue }
            set record [_get $id $owner]
            if {$record eq ""} { continue }
            lappend found $key
            if {![dict exists $flags -notouch] && ![dict exists $flags -count]} {
                _put $id [_touch $record] $owner
            }
        }
        if {[dict exists $flags -count]} { return [llength $found] }
        return [lsort $found]
    }

    proc _delete_subtable {subtable owner} {
        variable group
        variable primary
        variable peer
        foreach slot [dict keys $primary] {
            set id [lindex $slot 1]
            if {[lindex $id 0] eq $group && [lindex $id 1] eq $subtable} { _remove $id $owner }
        }
        foreach id [dict keys $peer] {
            if {[lindex $id 0] eq $group && [lindex $id 1] eq $subtable} { dict unset peer $id }
        }
    }

    proc _timer {field id owner record words flags} {
        set now [_now_ms]
        if {$record eq ""} { return "" }
        set index [expr {$field eq "timeout" ? 1 : 2}]
        set duration [lindex $record $index]
        set anchor [lindex $record [expr {$index + 2}]]
        set remaining [dict exists $flags -remaining]
        set elapsed [expr {$now - $anchor}]
        if {$remaining && $duration != -1} {
            set duration [expr {(1000 * $duration - $elapsed) / 1000}]
        }
        if {[llength $words] == 2} {
            set value [_duration [lindex $words 1]]
            if {$value != 0 && (!$remaining || $duration < 0 || ($value > 0 && $value < $duration))} {
                set duration $value
                if {$remaining && $value > 0} { set value [expr {$value + $elapsed / 1000}] }
                lset record $index $value
                _put $id $record $owner
            }
        }
        return $duration
    }

    proc execute {subcmd subtable flags words} {
        variable group
        variable live
        variable dag
        if {$subcmd eq "keys"} {
            set pattern "*"
            if {[llength $words]} { set pattern [lindex $words 0] }
            return [_keys $subtable $flags $pattern]
        }
        if {[llength $live] == 0} { return "" }
        set key [lindex $words 0]
        set hash [_placement_hash $subtable $key]
        set owner [_owner $hash $live $dag]
        set id [list $group $subtable $key]
        if {$subcmd eq "delete"} {
            if {[dict exists $flags -all]} {
                _delete_subtable $subtable $owner
            } else {
                _remove $id $owner
            }
            return ""
        }
        set record [_get $id $owner]
        set exists [expr {$record ne ""}]
        if {$subcmd eq "timeout" || $subcmd eq "lifetime"} {
            return [_timer $subcmd $id $owner $record $words $flags]
        }
        if {!$exists} {
            if {$subcmd eq "lookup" || [dict exists $flags -mustexist]} { return "" }
            set record [_new_record $hash]
        }
        set touch [expr {![dict exists $flags -notouch]}]
        set value [lindex $record 0]
        if {$subcmd eq "lookup" || ($exists && [dict exists $flags -excl])} {
            if {$touch} { _put $id [_touch $record] $owner }
            return $value
        }
        switch -exact -- $subcmd {
            set {
                set value [lindex $words 1]
                set timeout 180
                set lifetime -1
                if {[llength $words] > 2} { set timeout [_duration [lindex $words 2]] }
                if {[llength $words] > 3} { set lifetime [_duration [lindex $words 3]] }
                if {$timeout != 0} { lset record 1 $timeout }
                if {$lifetime != 0} { lset record 2 $lifetime }
            }
            incr {
                if {$value eq ""} { set value 0 }
                set amount 1
                if {[llength $words] == 2} { set amount [lindex $words 1] }
                set value [expr {$value + $amount}]
            }
            append { append value [lindex $words 1] }
        }
        lset record 0 $value
        if {$touch} { set record [_touch $record] }
        _put $id $record $owner
        return $value
    }
}
