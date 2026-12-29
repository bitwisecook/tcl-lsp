oo::class create C {variable name; constructor {nm} {set name $nm}; method hello {name} {return $name}; method nm {} {return $name}}
set c [C new a]; puts [$c hello b][$c nm]
