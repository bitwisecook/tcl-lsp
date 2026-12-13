foreach class {class1 class2 class3} {oo::class create $class}
foreach class {class1 class2 class3} {
    oo::define $class {method m {} {return reached}}
}
set instance [class1 new]
puts [$instance m]
