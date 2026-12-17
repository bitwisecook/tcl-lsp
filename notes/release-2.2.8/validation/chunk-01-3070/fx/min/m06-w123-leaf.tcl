namespace eval lib {proc other {} {return O}; namespace export other}
namespace eval n {puts "S=[catch {other} v]|$v"}
