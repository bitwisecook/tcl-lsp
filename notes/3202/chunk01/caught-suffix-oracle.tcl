namespace eval ::T {}
proc ::helper {} {return done}
if {$argc && [lindex $argv 0] eq "control"} {
    catch {set unrelated 1}
} else {
    catch {foreach x {} {error stop}; proc ::T::helper {} {error stop}}
}
proc ::T::prefix {} {helper}
puts [list [catch {::T::prefix} result] $result]
