# One shell-neutral script for both adapter implementations at Tcl 8.6 and 9.0.
# Prints {case status result errorCode}; package provide queries expose retained spelling.
proc emit {case command} {
    set ::errorCode SENTINEL
    set status [catch $command result]
    puts [list $case $status $result $::errorCode]
}

emit vcompare_suffix [list package vcompare 1.2+x 1.2]
emit provide_suffix [list package provide provided_suffix 1.2+x]
emit provide_suffix_query [list package provide provided_suffix]
emit ifneeded_suffix [list package ifneeded ifneeded_suffix 1.2+x {}]
emit provide_malformed [list package provide malformed_provide 1.x]
emit ifneeded_malformed [list package ifneeded malformed_ifneeded 1.x {}]
emit require_malformed [list package require absent_version x.y]
emit requirement_range_malformed [list package require absent_range 1-2-3]
emit require_suffix [list package require absent_suffix 1.2+x]

emit provide_first_numeric [list package provide equal_provided 1.2]
emit exact_equal_spelling [list package require -exact equal_provided 1.2.0]
emit provide_equal_spelling [list package provide equal_provided 1.2.0]
emit provide_numeric_query [list package provide equal_provided]

emit provide_first_suffix [list package provide equal_suffix_provided 1.2+x]
emit exact_equal_suffix [list package require -exact equal_suffix_provided 1.2+y]
emit provide_suffix_query_again [list package provide equal_suffix_provided]
