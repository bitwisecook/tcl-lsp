set d /tmp
namespace eval n {variable dir [file join $::d x]}
set d /usr
puts $n::dir$d
