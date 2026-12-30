# Class operations Tcl refuses on every run

## Question

Which `TclOO` operations does each release refuse whenever they run, and with which message? This decides what W159 reports and the text it quotes; it does not measure the analyser.

## Assumptions

Each row used a fresh process on 2026-12-30 UTC with the exact script below on standard input, no command-line arguments and `LC_ALL=C`. Other inherited environment details: Not recorded. The rows are the session's reference `tclsh` builds. Each case runs in its own child interpreter, so no case sees the names of another. The class-level commands of Tcl 9.0 do not exist in 8.6, which reports them as invalid command names.

## Script

```tcl-visible
puts [list VERSION [info patchlevel]]
foreach {name script} {
    next_without_parent {
        oo::class create A {method m {} {next}}
        A create a
        a m
    }
    next_in_constructor {
        oo::class create A {constructor {} {next}}
        A create a
    }
    nextto_outside_the_chain {
        oo::class create B {}
        oo::class create A {method m {} {nextto B}}
        A create a
        a m
    }
    own_superclass {
        oo::class create A {}
        oo::define A superclass A
    }
    own_mixin {
        oo::class create A {}
        oo::define A mixin A
    }
    superclass_cycle {
        oo::class create A {}
        oo::class create B {superclass A}
        oo::define A superclass B
    }
    duplicate_superclass {
        oo::class create A {}
        oo::class create B {superclass A A}
    }
    object_as_superclass {
        oo::class create A {}
        A create x
        oo::class create B {superclass x}
    }
    object_name_in_use {
        oo::class create A {}
        A create x
        A create x
    }
    class_name_in_use {
        oo::class create A {}
        oo::class create A {}
    }
    define_an_object {
        oo::class create A {}
        A create x
        oo::define x {method m {} {}}
    }
    copy_a_procedure {
        proc p {} {}
        oo::copy p q
    }
    info_class_of_an_object {
        oo::class create A {}
        A create x
        info class methods x
    }
    info_class_operation {
        oo::class create A {}
        info class methdos A
    }
    info_object_operation {
        oo::class create A {}
        info object methdos A
    }
    slot_operation {
        oo::class create A {}
        oo::class create B {mixin -bogus A}
    }
    qualified_variable {
        oo::class create A {variable a::b}
    }
    array_element_variable {
        oo::class create A {variable a(b)}
    }
    varname_without_a_name {
        oo::class create A {method m {} {my varname}}
        A create a
        a m
    }
    destroyed_object {
        oo::class create A {method m {} {}}
        set o [A new]
        $o destroy
        $o m
    }
    forward_argument_count {
        oo::class create A {forward f string length}
        A create a
        a f x y
    }
    callback_method {
        oo::class create A {method m {} {callback nope}}
        A create a
        eval [a m]
    }
    link_method {
        oo::class create A {constructor {} {link nope}; method m {} {nope}}
        A create a
        a m
    }
    myclass_method {
        oo::class create A {method m {} {myclass nope}}
        A create a
        a m
    }
    class_method_argument_count {
        oo::class create A {classmethod c {a} {}}
        A c
    }
    class_variable_never_set {
        oo::class create A {method m {} {classvariable zz; puts $zz}}
        A create a
        a m
    }
    property_kind {
        oo::configurable create A {property x -kind bogus}
    }
    property_option {
        oo::configurable create A {property x -bogus 1}
    }
    property_name {
        oo::configurable create A {property a::b}
    }
    property_never_set {
        oo::configurable create A {property x}
        A create a
        a configure -x
    }
    singleton_name {
        oo::singleton create A {}
        A create x
    }
    abstract_instance {
        oo::abstract create A {}
        A new
    }
} {
    set child [interp create]
    set code [catch {$child eval $script} message]
    puts [list $name $code $message]
    interp delete $child
}
```

## Results

### Tcl 8.6.18

- Launch argv: `tclsh8.6`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.6.18
next_without_parent 1 {no next method implementation}
next_in_constructor 1 {no next constructor implementation}
nextto_outside_the_chain 1 {method has no non-filter implementation by "B"}
own_superclass 1 {attempt to form circular dependency graph}
own_mixin 1 {may not mix a class into itself}
superclass_cycle 1 {attempt to form circular dependency graph}
duplicate_superclass 1 {class should only be a direct superclass once}
object_as_superclass 1 {only a class can be a superclass}
object_name_in_use 1 {can't create object "x": command already exists with that name}
class_name_in_use 1 {can't create object "A": command already exists with that name}
define_an_object 1 {x does not refer to a class}
copy_a_procedure 1 {p does not refer to an object}
info_class_of_an_object 1 {"x" is not a class}
info_class_operation 1 {unknown or ambiguous subcommand "methdos": must be call, constructor, definition, destructor, filters, forward, instances, methods, methodtype, mixins, subclasses, superclasses, or variables}
info_object_operation 1 {unknown or ambiguous subcommand "methdos": must be call, class, definition, filters, forward, isa, methods, methodtype, mixins, namespace, variables, or vars}
slot_operation 1 {unknown method "-bogus": must be -append, -clear or -set}
qualified_variable 1 {invalid declared variable name "a::b": must not contain namespace separators}
array_element_variable 1 {invalid declared variable name "a(b)": must not refer to an array element}
varname_without_a_name 1 {wrong # args: should be "my varname varName"}
destroyed_object 1 {invalid command name "::oo::Obj243"}
forward_argument_count 1 {wrong # args: should be "a f string"}
callback_method 1 {invalid command name "callback"}
link_method 1 {invalid command name "link"}
myclass_method 1 {invalid command name "myclass"}
class_method_argument_count 1 {invalid command name "classmethod"}
class_variable_never_set 1 {invalid command name "classvariable"}
property_kind 1 {invalid command name "oo::configurable"}
property_option 1 {invalid command name "oo::configurable"}
property_name 1 {invalid command name "oo::configurable"}
property_never_set 1 {invalid command name "oo::configurable"}
singleton_name 1 {invalid command name "oo::singleton"}
abstract_instance 1 {invalid command name "oo::abstract"}
```

- Standard error: empty

### Tcl 9.0.5

- Launch argv: `tclsh9.0`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.0.5
next_without_parent 1 {no next method implementation}
next_in_constructor 1 {no next constructor implementation}
nextto_outside_the_chain 1 {method has no non-filter implementation by "B"}
own_superclass 1 {attempt to form circular dependency graph}
own_mixin 1 {may not mix a class into itself}
superclass_cycle 1 {attempt to form circular dependency graph}
duplicate_superclass 1 {class should only be a direct superclass once}
object_as_superclass 1 {only a class can be a superclass}
object_name_in_use 1 {can't create object "x": command already exists with that name}
class_name_in_use 1 {can't create object "A": command already exists with that name}
define_an_object 1 {x does not refer to a class}
copy_a_procedure 1 {p does not refer to an object}
info_class_of_an_object 1 {"x" is not a class}
info_class_operation 1 {unknown or ambiguous subcommand "methdos": must be call, constructor, definition, definitionnamespace, destructor, filters, forward, instances, methods, methodtype, mixins, properties, subclasses, superclasses, or variables}
info_object_operation 1 {unknown or ambiguous subcommand "methdos": must be call, class, creationid, definition, filters, forward, isa, methods, methodtype, mixins, namespace, properties, variables, or vars}
slot_operation 1 {unknown method "-bogus": must be -append, -appendifnew, -clear, -prepend, -remove or -set}
qualified_variable 1 {invalid declared variable name "a::b": must not contain namespace separators}
array_element_variable 1 {invalid declared variable name "a(b)": must not refer to an array element}
varname_without_a_name 1 {wrong # args: should be "my varname varName"}
destroyed_object 1 {invalid command name "::oo::Obj456"}
forward_argument_count 1 {wrong # args: should be "a f string"}
callback_method 1 {unknown method "nope": must be <cloned>, destroy, eval, m, unknown, variable or varname}
link_method 1 {unknown method "nope": must be <cloned>, destroy, eval, m, unknown, variable or varname}
myclass_method 1 {unknown method "nope": must be <cloned>, create, createWithNamespace, destroy, eval, new, unknown, variable or varname}
class_method_argument_count 1 {wrong # args: should be "A c a"}
class_variable_never_set 1 {can't read "zz": no such variable}
property_kind 1 {bad kind "bogus": must be readable, readwrite, or writable}
property_option 1 {bad option "-bogus": must be -get, -kind, or -set}
property_name 1 {bad property name "a::b": must not contain namespace separators}
property_never_set 1 {can't read "x": no such variable}
singleton_name 1 {unknown method "create": must be destroy or new}
abstract_instance 1 {unknown method "new": must be destroy}
```

- Standard error: empty

### Tcl 9.1.0

- Launch argv: `tclsh9.1`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.1.0
next_without_parent 1 {no next method implementation}
next_in_constructor 1 {no next constructor implementation}
nextto_outside_the_chain 1 {method has no non-filter implementation by "B"}
own_superclass 1 {attempt to form circular dependency graph}
own_mixin 1 {may not mix a class into itself}
superclass_cycle 1 {attempt to form circular dependency graph}
duplicate_superclass 1 {class should only be a direct superclass once}
object_as_superclass 1 {only a class can be a superclass}
object_name_in_use 1 {can't create object "x": command already exists with that name}
class_name_in_use 1 {can't create object "A": command already exists with that name}
define_an_object 1 {x does not refer to a class}
copy_a_procedure 1 {p does not refer to an object}
info_class_of_an_object 1 {"x" is not a class}
info_class_operation 1 {unknown or ambiguous subcommand "methdos": must be call, constructor, definition, definitionnamespace, destructor, filters, forward, instances, methods, methodtype, mixins, properties, subclasses, superclasses, or variables}
info_object_operation 1 {unknown or ambiguous subcommand "methdos": must be call, class, creationid, definition, filters, forward, isa, methods, methodtype, mixins, namespace, properties, variables, or vars}
slot_operation 1 {unknown method "-bogus": must be -append, -appendifnew, -clear, -prepend, -remove or -set}
qualified_variable 1 {invalid declared variable name "a::b": must not contain namespace separators}
array_element_variable 1 {invalid declared variable name "a(b)": must not refer to an array element}
varname_without_a_name 1 {wrong # args: should be "my varname varName"}
destroyed_object 1 {invalid command name "::oo::Obj456"}
forward_argument_count 1 {wrong # args: should be "a f string"}
callback_method 1 {unknown method "nope": must be <cloned>, destroy, eval, m, unknown, variable or varname}
link_method 1 {unknown method "nope": must be <cloned>, destroy, eval, m, unknown, variable or varname}
myclass_method 1 {unknown method "nope": must be <cloned>, create, createWithNamespace, destroy, eval, new, unknown, variable or varname}
class_method_argument_count 1 {wrong # args: should be "A c a"}
class_variable_never_set 1 {can't read "zz": no such variable}
property_kind 1 {bad kind "bogus": must be readable, readwrite, or writable}
property_option 1 {bad option "-bogus": must be -get, -kind, or -set}
property_name 1 {bad property name "a::b": must not contain namespace separators}
property_never_set 1 {can't read "x": no such variable}
singleton_name 1 {unknown method "create": must be destroy or new}
abstract_instance 1 {unknown method "new": must be destroy}
```

- Standard error: empty
