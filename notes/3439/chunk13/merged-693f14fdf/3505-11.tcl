proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 puts <[id [c]\	]>
 puts <[id [c]\	][id x]>
}
p
