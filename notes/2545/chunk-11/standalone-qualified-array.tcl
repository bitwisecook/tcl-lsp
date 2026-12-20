
::tcl::array::set probe {k value}
::tcl::array::default set probe fallback
set status [catch {array n probe}]
set code $::errorCode
set before [list [::tcl::array::exists probe] [::tcl::array::get probe] \
    [::tcl::array::names probe] [::tcl::array::size probe] \
    [::tcl::array::default get probe]]
::tcl::array::unset probe
set ::out [list $status $code $before [array exists probe]]

puts $::out
