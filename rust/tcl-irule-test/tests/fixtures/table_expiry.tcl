# STATE-6 table replay for BIG-IP 21.1.0.1.
proc assert_eq {actual expected label} {
    if {$actual ne $expected} { error "$label: expected <$expected>, got <$actual>" }
}

proc table_control {subtable subcmd args} {
    if {$subtable ne ""} { set args [linsert $args 0 -subtable $subtable] }
    return [eval [linsert $args 0 table $subcmd]]
}

::orch::init -tmos_version 21.1.0.1
::orch::configure_tests -tmm_count 4
::orch::configure -profiles {HTTP TCP}
::orch::tmm_select 0
foreach subtable {{} expiry} {
    foreach key {touch quiet remaining} {
        assert_eq [table_control $subtable set $key $key 6 15] $key set
    }
}

::orch::step_time 1000
::orch::tmm_select 1
foreach subtable {{} expiry} {
    assert_eq [table_control $subtable timeout -remaining remaining] 5 idle-remaining
    assert_eq [table_control $subtable lifetime -remaining remaining] 14 lifetime-remaining
    assert_eq [table_control $subtable timeout remaining] 6 configured-idle
    assert_eq [table_control $subtable lifetime remaining] 15 configured-lifetime
}

::orch::step_time 2000
::orch::tmm_select 2
foreach subtable {{} expiry} {
    assert_eq [table_control $subtable lookup touch] touch touch
    assert_eq [table_control $subtable lookup -notouch quiet] quiet notouch
}
assert_eq [lsort [table keys -subtable expiry -notouch]] {quiet remaining touch} live-keys

::orch::step_time 2000
::orch::tmm_select 3
foreach subtable {{} expiry} {
    assert_eq [table_control $subtable timeout -remaining remaining] 1 metadata-does-not-touch
}

::orch::step_time 2000
::orch::tmm_select 0
foreach subtable {{} expiry} {
    assert_eq [table_control $subtable lookup touch] touch idle-was-extended
    assert_eq [table_control $subtable lookup -notouch quiet] {} quiet-expired
    assert_eq [table_control $subtable lifetime remaining] {} idle-expired
}
assert_eq [table keys -notouch -subtable expiry] touch expired-keys

foreach delay {4000 3000} {
    ::orch::step_time $delay
    ::orch::tmm_select 1
    foreach subtable {{} expiry} {
        assert_eq [table_control $subtable lookup touch] touch touched-again
    }
}

::orch::step_time 2500
::orch::tmm_select 2
foreach subtable {{} expiry} {
    assert_eq [table_control $subtable lookup touch] {} absolute-lifetime-expired
}
assert_eq [table keys -subtable expiry -notouch] {} expired-subtable
table set -subtable expiry fresh value 6 15
table delete -subtable expiry -all
assert_eq [table keys -subtable expiry -notouch] {} deleted-subtable

# STATE-6 follow-up, BIG-IP VE 21.1.0.1 build 0.0.26.
assert_eq [table keys -subtable never-set -count] 0 empty-key-count
foreach subtable {listing count notouch} {
    table set -subtable $subtable empty {} 6 30
    table set -subtable $subtable marker value 6 30
}
::orch::step_time 3000
assert_eq [lsort [table keys -subtable listing]] {empty marker} listing-with-empty-value
assert_eq [table keys -count -subtable count] 2 count-with-empty-value
assert_eq [lsort [table keys -subtable notouch -notouch]] {empty marker} notouch-with-empty-value
::orch::step_time 5000
assert_eq [lsort [table keys -subtable listing -notouch]] {empty marker} listing-refreshed-deadline
assert_eq [table keys -subtable count -notouch] {} count-original-deadline
assert_eq [table keys -subtable notouch -notouch] {} notouch-original-deadline
::orch::step_time 1500
assert_eq [table keys -subtable listing -notouch] {} listing-refreshed-idle-expiry

# The appliance rejected these at rule load. Exercise rejection in the mock's
# command interface and check the static option relation on product surfaces.
set code [catch {table keys -subtable listing -notouch -count} result]
assert_eq [list $code $result] {1 {mismatch option:-count}} notouch-count-rejected
set code [catch {table keys -subtable listing -count -notouch} result]
assert_eq [list $code $result] {1 {mismatch option:-notouch}} count-notouch-rejected

foreach subtable {listing count notouch} {
    table delete -subtable $subtable -all
}
set result {STATE-6 replay OK}
