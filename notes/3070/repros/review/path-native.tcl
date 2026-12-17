proc original {old} {return original}
rename original abs
namespace eval n {namespace path ::tcl::mathfunc; puts [abs -5]}
