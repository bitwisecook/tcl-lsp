proc listBraced {} {list pre[set x {]}]post; return $x}
proc indexQuoted {} {lindex pre[set x "]"]post 0; return $x}
proc listEscaped {} {list pre[set x \]]post; return $x}
proc listComment {} {list pre[# ] inside a comment
set x ready]post; return $x}
puts [listBraced]
puts [indexQuoted]
puts [listEscaped]
puts [listComment]
proc listValue {} {set q [list pre[set x {] space}]post]; return $x}
proc listQuotedValue {} {set q [list "pre[set x "]"]post"]; return $x}
puts [listValue]
puts [listQuotedValue]
