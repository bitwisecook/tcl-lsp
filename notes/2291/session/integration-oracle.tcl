proc octal {} {return \101}
proc hex {} {return \x41}
proc prefixed {} {return a\101}
proc nested {} {if 1 {return \101}}
proc quoted {} {return "\101"}
proc newline {} {return \n}
proc braced {} {return {\101}}
proc mixed {} {set x B; return "\101$x"}
proc escaped_backslash {} {return "\\101"}
proc danger {} {error miscompiled}
proc inserted_bracket {} {return "\133danger\135"}
proc inserted_variable {} {return "\044\173value\175"}
proc live {} {return [list A B]}
puts [list [octal] [hex] [quoted] [string length [newline]] [braced] [mixed] [escaped_backslash] [inserted_bracket] [inserted_variable] [live]]
puts [list [prefixed] [nested]]
puts [list [catch {return \101} result] $result]
proc surrogate {} {return "\uD800"}
scan [surrogate] %c point
proc numeric {} {return [expr {6 * 7}]}
proc options {} {return -code ok "\101"}
puts [list [string length [surrogate]] $point [numeric] [options]]
