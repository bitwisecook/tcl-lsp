proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 puts <[id ${o p}\	]>
 puts <[id ${o p}\	][id x]>
}
p
