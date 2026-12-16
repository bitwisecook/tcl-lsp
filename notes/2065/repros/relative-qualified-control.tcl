namespace eval n {
    namespace eval tcl::tm {proc path args {return local}}
    puts [tcl::tm::path list]
    puts [catch {::tcl::tm::path list}]
}
puts [catch {tcl::tm::path list}]
