proc f {} {return [::tcl::info::level]}; puts [f]; puts [::tcl::info::exists x]; puts [::tcl::string::length abc]; puts [::tcl::dict::get {a 1} a]
