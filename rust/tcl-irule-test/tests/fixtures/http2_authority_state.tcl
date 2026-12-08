# Run with tclsh to exercise the HTTP/2 state projection in isolation.
source [file join [file dirname [info script]] .. .. tcl state_layers.tcl]
namespace eval ::tmm { variable tmos_version "21.1.0.1" }

proc assert_equal {actual expected} {
    if {$actual ne $expected} { error "expected <$expected>, got <$actual>" }
}

foreach authority {Example.COM:443 example.test. {[2001:db8::1]:8443}} {
    ::state::http::request::reset
    ::state::http2::reset
    ::state::http2::configure -pseudo_headers [dict create :authority $authority]
    ::state::http2::project_authority
    assert_equal $::state::http::request::host $authority
    assert_equal [::state::http::request::header values Host] [list $authority]
    ::state::http2::project_authority
    assert_equal [::state::http::request::header count Host] 1
}

::state::http::request::reset
::state::http2::configure -pseudo_headers [dict create :authority authority.test]
::state::http::request::header insert host first.test
::state::http::request::header insert host {Explicit.TEST.:443}
::state::http2::project_authority
assert_equal $::state::http::request::host {Explicit.TEST.:443}
assert_equal [::state::http::request::header values host] {first.test Explicit.TEST.:443}

::state::http::request::reset
::state::http2::reset
::state::http2::project_authority
assert_equal [::state::http::request::header count host] 0

set ::tmm::tmos_version "20.1.0"
::state::http2::configure -pseudo_headers [dict create :authority example.test]
::state::http2::project_authority
assert_equal [::state::http::request::header count host] 0
assert_equal $::state::http::request::host ""
puts "HTTP/2 authority state projection: ok"
