set k [Kid new]
puts [$k greet]
namespace eval other {
    set o [Kid new]
    puts [$o greet]
}
