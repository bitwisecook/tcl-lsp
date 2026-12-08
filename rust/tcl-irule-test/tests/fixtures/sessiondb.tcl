proc sessiondb_expect {actual expected} {
    if {$actual ne $expected} {
        error "expected [list $expected], got [list $actual]"
    }
}

# Use stable synthetic hashes so placement expectations are exact.
proc sessiondb_fixture_hash {bytes} {
    binary scan $bytes H* ::sessiondb_hash_input
    switch -exact -- $bytes {
        lost - shared - timers - erased { return 1 }
        moves { return 3 }
        co-located { return 2 }
        dag { return 0xc07 }
        default { return 0 }
    }
}

::orch::configure_tests -tmm_count 4 -tmm_select auto
sessiondb_expect [::orch::sessiondb_owner a] 0
sessiondb_expect [::orch::sessiondb_owner b] 1
::orch::load_irule {
    when RULE_INIT { set static::hits 0 }
    when HTTP_REQUEST { incr static::hits }
}
::orch::sessiondb_hash sessiondb_fixture_hash
sessiondb_expect [::orch::sessiondb_owner lost] 1
sessiondb_expect [::orch::sessiondb_owner moves] 3
sessiondb_expect [::orch::sessiondb_owner a co-located] 2
sessiondb_expect [::orch::sessiondb_owner b co-located] 2
sessiondb_expect $::sessiondb_hash_input 636f2d6c6f6361746564
::orch::sessiondb_owner "é\u0000"
sessiondb_expect $::sessiondb_hash_input c3a900
::orch::tmm_select 1
set ::static::hits 5
table set lost lost-value
table set moves surviving-value
table set -subtable co-located a A
table set -subtable co-located b B
::orch::tmm_select 2
sessiondb_expect [table lookup moves] surviving-value
sessiondb_expect [table keys -subtable co-located -count] 2
::orch::tmm_select 1
::orch::tmm_down 1
sessiondb_expect [::orch::tmm_current] ""
sessiondb_expect [::orch::tmm_ids] {0 2 3}
sessiondb_expect [catch {::orch::tmm_select 1}] 1
sessiondb_expect [expr {[lsearch -exact [::orch::tmm_ids] [::orch::fakecmp_which_tmm]] >= 0}] 1
set suggested {}
foreach {id tuples} [::orch::fakecmp_suggest_sources] { lappend suggested $id }
sessiondb_expect [lsort -integer $suggested] {0 2 3}
set predicted [::orch::fakecmp_which_tmm]
::orch::run_http_request
sessiondb_expect [::orch::tmm_current] $predicted
sessiondb_expect [::orch::tmm_get_static $predicted hits] 1
sessiondb_expect [::orch::tmm_get_static 1 hits] ""
sessiondb_expect [table lookup lost] ""
sessiondb_expect [::orch::sessiondb_owner moves] 0
sessiondb_expect [table lookup moves] surviving-value
sessiondb_expect [table keys -subtable co-located -notouch] {a b}
::orch::tmm_up 1
::orch::tmm_select 1
sessiondb_expect [::orch::tmm_get_static 1 hits] 0
sessiondb_expect [::orch::sessiondb_owner moves] 3
sessiondb_expect [table lookup moves] surviving-value

::orch::sessiondb_scope cluster
::orch::sessiondb_mirror cluster
table set timers value 7 10
table set erased dead indefinite
table delete erased
::orch::sessiondb_advance 4
sessiondb_expect [table timeout -remaining timers] 3
sessiondb_expect [table lookup timers] value
::orch::tmm_down 1
sessiondb_expect [table timeout -remaining timers] 7
sessiondb_expect [table lifetime -remaining timers] 6
sessiondb_expect [table lookup erased] ""
::orch::sessiondb_advance 6
sessiondb_expect [table lookup timers] ""
::orch::tmm_up 1

::orch::sessiondb_scope simultaneous
::orch::sessiondb_mirror cluster {1 3}
table set lost both-copies-down
::orch::tmm_down {1 3}
sessiondb_expect [::orch::tmm_ids] {0 2}
sessiondb_expect [table lookup lost] ""
::orch::tmm_up 1
::orch::tmm_up 3

::orch::sessiondb_scope mirrored-group
::orch::sessiondb_mirror peer
table set shared standby 20 30
table set erased deleted
table delete erased
::orch::sessiondb_advance 2
::orch::tmm_down 1
sessiondb_expect [table lookup shared] ""
::orch::sessiondb_scope other-group
table set shared unrelated
::orch::sessiondb_scope mirrored-group
::orch::sessiondb_failover
sessiondb_expect [table lookup -notouch shared] standby
sessiondb_expect [table timeout -remaining shared] 18
sessiondb_expect [table lifetime -remaining shared] 28
sessiondb_expect [table lookup erased] ""
::orch::sessiondb_scope other-group
sessiondb_expect [table lookup shared] unrelated
::orch::tmm_up 1

::orch::sessiondb_scope dag-group
set map [list 0x7ff {{a 8 2} {b 4 2}} {{a 8} 0 {a 9} 1 {b 4} 2 {b 5} 3}]
::orch::sessiondb_placement $map
sessiondb_expect [::orch::sessiondb_owner dag] 3
table set dag DAG-value
sessiondb_expect [catch {::orch::tmm_down 3 $map}] 1
sessiondb_expect [::orch::tmm_ids] {0 1 2 3}
sessiondb_expect [table lookup dag] DAG-value
set replacement [list 0x7ff {{a 8 2} {b 4 2}} {{a 8} 0 {a 9} 0 {b 4} 3 {b 5} 2}]
::orch::tmm_down 1 $replacement
sessiondb_expect [::orch::sessiondb_owner dag] 2
sessiondb_expect [table lookup dag] DAG-value
::orch::tmm_up 1
sessiondb_expect [::orch::sessiondb_owner dag] 3
sessiondb_expect [table lookup dag] DAG-value

::orch::sessiondb_scope commands
sessiondb_expect [table replace absent value] ""
sessiondb_expect [table incr -mustexist absent] ""
sessiondb_expect [table append -mustexist absent value] ""
table set item 1 60 70
sessiondb_expect [table add item other] 1
sessiondb_expect [table incr item 3] 4
sessiondb_expect [table append item x] 4x
sessiondb_expect [table timeout item] 60
sessiondb_expect [table lifetime item] 70
sessiondb_expect [table set -notouch item updated 0 0] updated
sessiondb_expect [table timeout item] 60
table set -subtable {} item named-empty
sessiondb_expect [table lookup -subtable {} item] named-empty
table set -- -key dashed
sessiondb_expect [table lookup -- -key] dashed
table delete -subtable {} -all
sessiondb_expect [table lookup -subtable {} item] ""
sessiondb_expect [table lookup item] updated
sessiondb_expect [table timeout absent] ""

::orch::tmm_down [::orch::tmm_ids]
sessiondb_expect [::orch::sessiondb_owner item] ""
sessiondb_expect [::orch::fakecmp_which_tmm] ""
sessiondb_expect [table lookup item] ""
sessiondb_expect [table set offline value] ""
sessiondb_expect [catch {::orch::run_http_request}] 1
::orch::tmm_up 2
sessiondb_expect [::orch::sessiondb_owner item] 2
sessiondb_expect [table lookup offline] ""
table set item recovered
sessiondb_expect [table lookup item] recovered
::orch::reset
sessiondb_expect [::orch::tmm_ids] {0 1 2 3}
sessiondb_expect [table lookup item] ""
set sessiondb_result passed
