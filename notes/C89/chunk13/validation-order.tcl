proc observe {label script} {
    set ::body no
    set ::handler no
    set ::final no
    set status [catch $script result options]
    set code {}
    if {[dict exists $options -errorcode]} {set code [dict get $options -errorcode]}
    puts [list $label $status $result $::body $::handler $::final $code]
}
set bad_list "message \{options"
set bad_pattern "PREFIX \{rest"
observe bad-on-vs-later-type {
    try {set ::body yes} on error $::bad_list {set ::handler yes} bad_clause finally {set ::final yes}
}
observe bad-on-vs-later-trap-pattern {
    try {set ::body yes} on error $::bad_list {set ::handler yes} trap $::bad_pattern {} {set ::handler yes} finally {set ::final yes}
}
observe good-on-vs-later-type {
    try {set ::body yes} on error {message options} {set ::handler yes} bad_clause finally {set ::final yes}
}
observe bad-trap-pattern-vs-bad-vars {
    try {set ::body yes} trap $::bad_pattern $::bad_list {set ::handler yes} finally {set ::final yes}
}
observe bad-on-code-vs-bad-vars {
    try {set ::body yes} on unknown_code $::bad_list {set ::handler yes} finally {set ::final yes}
}
observe bad-trap-unmatched {
    try {set ::body yes; error body {} {BODY CODE}} trap UNMATCHED $::bad_list {set ::handler yes} finally {set ::final yes}
}
observe bad-on-unmatched {
    try {set ::body yes; return -level 0 normal} on error $::bad_list {set ::handler yes} finally {set ::final yes}
}
observe bad-on-fallthrough {
    try {set ::body yes} on error $::bad_list - finally {set ::final yes}
}
observe good-on-fallthrough {
    try {set ::body yes} on error {message options} - finally {set ::final yes}
}
observe empty-names-control {
    try {set ::body yes; error body {} {BODY CODE}} on error {} {set ::handler yes; list [info exists message] [info exists options]} finally {set ::final yes}
}
observe one-name-control {
    try {set ::body yes; error body {} {BODY CODE}} on error {message} {set ::handler yes; list $message [info exists options]} finally {set ::final yes}
}
observe two-names-control {
    try {set ::body yes; error body {} {BODY CODE}} trap BODY {message options} {set ::handler yes; list $message [dict get $options -errorcode]} finally {set ::final yes}
}
observe extra-names-control {
    try {set ::body yes; error body {} {BODY CODE}} trap BODY {message options extra} {set ::handler yes; list $message [dict get $options -errorcode] [info exists extra]} finally {set ::final yes}
}
