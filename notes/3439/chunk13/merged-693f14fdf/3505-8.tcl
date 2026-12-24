proc id x {return $x}
proc c {} {return q}
proc p {} {
 set v b; set {o p} b; set a(k) b
 puts <[id $a(k)\ ]>
 puts <[id $a(k)\ ][id x]>
}
p
