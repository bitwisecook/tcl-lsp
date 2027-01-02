# An alias to an element of an unset array still owns a cell that takes traces.
array set old_array {k old}
upvar #0 old_array(k) old_link
unset old_array
array set old_array {k replacement}
puts "detached-copy: [catch {upvar 0 old_link old_link_copy} m] $m"
trace add variable old_link write list
puts "detached-traces: [list [trace info variable old_link_copy] [trace info variable old_array(k)]]"
trace remove variable old_link_copy write list
puts "detached-untraced: [list [trace info variable old_link]]"
namespace eval ::detached_owner {array set a {k value}}
upvar #0 ::detached_owner::a(k) detached_owner_link
unset ::detached_owner::a
trace add variable detached_owner_link unset list
namespace delete ::detached_owner
puts "detached-owner-traces: [list [trace info variable detached_owner_link]]"
puts "detached-invalid-traces: [list [trace info variable detached_owner_link(k)]]"
trace remove variable detached_owner_link unset list
