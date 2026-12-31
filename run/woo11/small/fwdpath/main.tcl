proc f x {}
namespace eval w {proc f args {return $args}}
oo::class create C {forward m f
constructor {} {namespace path ::w}}
puts [[C new] m 1 2]
