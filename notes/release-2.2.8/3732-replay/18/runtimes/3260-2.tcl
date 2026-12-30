foreach c {::tcl::info::exists ::tcl::info::level ::tcl::namespace::current ::tcl::file::tail ::tcl::string::length ::tcl::dict::get ::tcl::array::names ::tcl::clock::seconds} {puts "$c [info commands $c]"}
catch {set m [namespace ensemble configure string -map]; dict set m rev ::rv; proc ::rv s {return R$s}; namespace ensemble configure string -map $m; puts [string rev ab]}
