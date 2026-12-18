#!/usr/bin/env python3
"""Adds g10 (definer body commands, valid per tclsh) and g11 (extra checks) fixtures to ../fixtures/p2 (does not wipe)."""
import os
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'fixtures', 'p2')
F = {}
def add(name, text):
    F[name] = '# tcl-dialect: tcl8.6\n' + text.strip('\n') + '\n'
clay_body = {
 'Array': 'Array arr {a 1}', 'Class_Method': 'Class_Method cm {} {return 1}', 'Delegate': 'Delegate <server> {\n        description {x}\n    }',
 'Dict': 'Dict d {a 1}', 'Ensemble': 'Ensemble e::sub {a} {return $a}', 'Method': 'Method m {} {return 1}',
 'Option': 'Option o {default 1}', 'Option_Class': 'Option_Class oc {widget entry}', 'Variable': 'Variable v {}',
 'aliases': 'aliases ::oo::object', 'class_method': 'class_method cm {} {return 1}', 'clay': 'clay set property color red',
 'constructor': 'constructor {} {set x 1}', 'deletemethod': 'method m {} {}\n    deletemethod m', 'destructor': 'destructor {set x 1}',
 'export': 'method m {} {}\n    export m', 'filter': 'method f {} {next}\n    filter f', 'forward': 'forward f string length',
 'method': 'method m {} {return 1}', 'mixin': 'mixin ::oo::object', 'renamemethod': 'method m {} {}\n    renamemethod m n',
 'self': 'self method sm {} {return 1}', 'superclass': 'superclass ::oo::object', 'unexport': 'method m {} {}\n    unexport m',
 'variable': 'variable v',
}
tool_body = {
 'aliases': 'aliases ::oo::object', 'array': 'array arr {a 1}', 'array_ensemble': 'array_ensemble ae arrv {}', 'arrayobj': 'arrayobj ao arrv',
 'class_method': 'class_method cm {} {return 1}', 'component': 'component comp {class ::oo::object}', 'constructor': 'constructor {} {set x 1}',
 'coroutine': 'coroutine co {} {yield 1}', 'deletemethod': 'method m {} {}\n    deletemethod m', 'destructor': 'destructor {set x 1}',
 'dict_ensemble': 'dict_ensemble de dictv {}', 'dictobj': 'dictobj dobj dictv', 'export': 'method m {} {}\n    export m',
 'filter': 'method f {} {next}\n    filter f', 'forward': 'forward f string length', 'meta': 'meta set info x y',
 'method': 'method m {} {return 1}', 'mixin': 'mixin ::oo::object', 'option': 'option o {default 1}', 'option_class': 'option_class oc {widget entry}',
 'property': 'property p 1', 'renamemethod': 'method m {} {}\n    renamemethod m n', 'self': 'self method sm {} {return 1}',
 'superclass': 'superclass ::oo::object', 'unexport': 'method m {} {}\n    unexport m', 'variable': 'variable v',
}
for d, tbl in (('clay', clay_body), ('tool', tool_body)):
    for k, b in tbl.items():
        add(f'g10-{d}-body-{k}', f'package require {d}\n{d}::define Foo {{\n    {b}\n}}\n')
        add(f'g10-{d}-nopkg-body-{k}', f'{d}::define Foo {{\n    {b}\n}}\n')
# extras
add('g11-clay-dict-getnull', 'package require clay\nclay::define Foo {\n    method m {d} {return [dict getnull $d a]}\n}\n')
add('g11-oo-dict-getnull', 'package require clay\noo::class create Foo {\n    method m {d} {return [dict getnull $d a]}\n}\n')
add('g11-clay-method-uses-clay-dict', 'package require clay\nclay::define Foo {\n    method m {} {return [::clay::dict get {a 1} a]}\n}\n')
add('g11-clay-in-ns-with-proc-call', 'package require clay\nnamespace eval ns {\n    proc helper {} {return 1}\n    clay::define Foo {\n        method m {} {return [helper]}\n    }\n    proc later {} {return 2}\n}\n')
add('g11-clay-proc-defined-after', 'package require clay\nclay::define Foo {\n    method m {} {return [later]}\n}\nproc later {} {return 2}\n')
add('g11-clay-method-var-set-in-ctor', 'package require clay\nclay::define Foo {\n    constructor {} {my variable v; set v 1}\n    method m {} {my variable v; return $v}\n}\n')
add('g11-clay-method-references-class-var', 'package require clay\nclay::define Foo {\n    variable v 1\n    method m {} {return $v}\n}\n')
add('g11-clay-method-global', 'package require clay\nset ::g 1\nclay::define Foo {\n    method m {} {global g; return $g}\n}\n')
add('g11-clay-method-self-class-new', 'package require clay\nclay::define Foo {\n    method m {} {return [[self class] new]}\n}\n')
add('g11-clay-method-args-star', 'package require clay\nclay::define Foo {\n    method m {args} {return [llength $args]}\n}\n[Foo new] m 1 2 3\n')
add('g11-clay-method-call-wrong-arity', 'package require clay\nclay::define Foo {\n    method m {a b} {return $a$b}\n}\n[Foo new] m 1\nset o [Foo new]\n$o m 1 2 3\n')
add('g11-clay-method-call-via-my-wrong-arity', 'package require clay\nclay::define Foo {\n    method m {a b} {return $a$b}\n    method n {} {return [my m 1]}\n}\n')
add('g11-clay-double-define-conflict', 'package require clay\nclay::define Foo {\n    method m {a} {return $a}\n}\nclay::define Foo {\n    method m {a b} {return $a$b}\n}\n[Foo new] m 1\n')
add('g11-oo-new-obj-methods-via-clay-super', 'package require clay\nclay::define Base {\n    method bm {x} {return $x}\n}\noo::class create Sub {\n    superclass Base\n}\n[Sub new] bm\n')
add('g11-clay-subclass-ctor-super', 'package require clay\nclay::define Base {\n    constructor {a} {set x $a}\n}\nclay::define Sub {\n    superclass Base\n    constructor {a} {next $a}\n}\n[Sub new 1]\n')
add('g11-clay-define-in-ns-calls-ns-var', 'package require clay\nnamespace eval ns {\n    variable cfg\n    clay::define Foo {\n        method m {} {variable cfg; return $cfg}\n    }\n}\n')
add('g11-tool-option-config-call', 'package require tool\ntool::define Foo {\n    option color {default red}\n    method m {} {return [my cget color]}\n}\nFoo create x\nx configure color blue\nx cget color\n')
add('g11-tool-bad-config', 'package require tool\ntool::define Foo {\n    option color {default red}\n}\nFoo create x\nx configure -nosuch 1\n')
add('g11-clay-practcl-style', 'package require clay\nclay::define ::practcl::foo {\n    superclass ::oo::object\n    method m {} {return 1}\n}\n')
add('g11-clay-define-twice-in-ns-different', 'package require clay\nnamespace eval a {\n    clay::define Foo {\n        method m {} {return 1}\n    }\n    clay::define Bar {\n        superclass Foo\n        method n {} {return [my m]}\n    }\n}\n')
add('g11-clay-super-qualified-in-ns', 'package require clay\nnamespace eval a {\n    clay::define Foo {\n        method m {} {return 1}\n    }\n}\nnamespace eval b {\n    clay::define Bar {\n        superclass ::a::Foo\n        method n {} {return [my m]}\n    }\n}\n')
add('g11-clay-super-relative-in-ns', 'package require clay\nnamespace eval a {\n    clay::define Foo {\n        method m {} {return 1}\n    }\n    clay::define Bar {\n        superclass Foo\n        method n {} {return [my m]}\n    }\n}\n')
for name, text in F.items():
    dd = os.path.join(root, name); os.makedirs(dd, exist_ok=True)
    open(os.path.join(dd, 'f.tcl'), 'w', newline='').write(text)
print(len(F), 'extra fixtures')
open(os.path.join(root, '..', '..', 'raw', 'p2b-files.txt'), 'w').write('\n'.join(os.path.abspath(os.path.join(root, n, 'f.tcl')) for n in F) + '\n')
