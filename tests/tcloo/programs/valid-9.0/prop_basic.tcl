oo::configurable create C {property a b; property c -kind readable -get {return 3}; property d -set {my variable d; set d [string toupper $value]}; constructor {args} {my configure -a 1 {*}$args}}
set o [C new -b 2]; $o configure -d x
puts [$o configure -a][$o configure -b][$o configure -c][$o configure -d]; puts [$o configure]
