oo::class create C
oo::define C method a {} {return a}
oo::define C {method b {} {return b}}
oo::define C variable x y
oo::define C constructor {q} {set x $q; set y 2}
oo::define C method c {} {return $x$y}
oo::define C export a
oo::define C destructor {puts gone}
set o [C new 3]; puts [$o a][$o b][$o c]; $o destroy
