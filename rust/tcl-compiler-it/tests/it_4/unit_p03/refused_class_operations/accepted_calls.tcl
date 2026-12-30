oo::class create Base {
  constructor {} {puts base}
  method m {a} {puts "base $a"}
  method guard {} {if {[self next] ne ""} {next}}
  method eval args {next {*}$args}
  classmethod c {a} {}
  forward len string length
  forward cat string cat a
  forward s string
  method cb {} {return [list [callback m] [callback eval] [callback later 1]]}
  method later x {}
  method v {} {my variable a; my varname a}
}
oo::class create Kid {superclass Base; constructor {} {next}; method m {a} {next $a; nextto Base $a}; destructor {puts bye}}
oo::class create Mix {method m {a} {next $a}}
oo::define Kid mixin Mix
Kid create k
k m 1
k guard
k len abc
k cat b c
k s length x
k cb
k v
Base c 1
