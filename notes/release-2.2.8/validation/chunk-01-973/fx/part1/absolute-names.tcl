proc helper {v} {return $v}
rename ::helper ::saved
puts [::saved a]
rename ::saved ::current
puts [::current b]
puts [catch {::saved c}]
rename ::current {}
puts [catch {::current d}]
oo::class create ::Sample {}
rename ::Sample {}
puts [catch {::Sample new}]
oo::class create ::Sample {}
puts [info object isa object [::Sample new]]
puts [catch {::ns::other}]
proc ::again {} {}
rename ::again {}
proc ::again {} {return ok}
puts [::again]
