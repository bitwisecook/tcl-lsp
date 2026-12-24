puts [catch {::tcl::string::length abc} e]:$e
puts [catch {::tcl::dict::get {a 1} a} e]:$e
puts [catch {::tcl::array::names x} e]:$e
puts [catch {::tcl::info::exists x} e]:$e
puts [catch {::tcl::clock::seconds} e]
puts [catch {::tcl::namespace::current} e]:$e
puts [catch {::tcl::file::tail a/b} e]:$e
