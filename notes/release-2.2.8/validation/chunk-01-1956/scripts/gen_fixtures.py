#!/usr/bin/env python3
"""Generate Part-2 fixtures into ../fixtures/p2/<id>/f.tcl . Each is runnable under tclsh with TCLLIBPATH+user set."""
import os, shutil
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'fixtures', 'p2')
shutil.rmtree(root, ignore_errors=True)
os.makedirs(root)
F = {}
def add(name, text):
    assert name not in F, name
    F[name] = '# tcl-dialect: tcl8.6\n' + text.strip('\n') + '\n'

REQ = {'clay': 'package require clay\n', 'tool': 'package require tool\n', 'oo': ''}
D = ['clay', 'tool']

# ---- G1: name forms ------------------------------------------------------
for d in D:
    r = REQ[d]
    body = 'method m {x} {return [my n $x]}\n    method n {x} {return $x}'
    add(f'g1-{d}-top-unqual', f'{r}{d}::define Foo {{\n    {body}\n}}\nset o [Foo new]\n$o m 1\n')
    add(f'g1-{d}-top-abscmd', f'{r}::{d}::define Foo {{\n    {body}\n}}\nset o [Foo new]\n$o m 1\n')
    add(f'g1-{d}-top-absname', f'{r}{d}::define ::Foo {{\n    {body}\n}}\nset o [::Foo new]\n$o m 1\n')
    add(f'g1-{d}-top-nsname', f'{r}namespace eval ns {{}}\n{d}::define ns::Foo {{\n    {body}\n}}\nset o [ns::Foo new]\n$o m 1\n')
    add(f'g1-{d}-top-absnsname', f'{r}namespace eval ns {{}}\n{d}::define ::ns::Foo {{\n    {body}\n}}\nset o [::ns::Foo new]\n$o m 1\n')
    add(f'g1-{d}-nseval-rel', f'{r}namespace eval ns {{\n    {d}::define Foo {{\n        {body}\n    }}\n    set o [Foo new]\n    $o m 1\n}}\n')
    add(f'g1-{d}-nseval-relns', f'{r}namespace eval ns {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\nset o [ns::Foo new]\n$o m 1\n')
    add(f'g1-{d}-nseval-abs', f'{r}namespace eval ns {{\n    {d}::define ::other::Foo {{\n        {body}\n    }}\n}}\nset o [::other::Foo new]\n$o m 1\n')
    add(f'g1-{d}-nseval-subrel', f'{r}namespace eval ns {{\n    namespace eval sub {{}}\n    {d}::define sub::Foo {{\n        {body}\n    }}\n}}\nset o [ns::sub::Foo new]\n$o m 1\n')
    add(f'g1-{d}-nseval-nested', f'{r}namespace eval a {{\n    namespace eval b {{\n        {d}::define Foo {{\n            {body}\n        }}\n        set o [Foo new]\n        $o m 1\n    }}\n}}\n')
    add(f'g1-{d}-nscurrent', f'{r}namespace eval ns {{\n    {d}::define [namespace current]::Foo {{\n        {body}\n    }}\n    set o [Foo new]\n}}\n')
    add(f'g1-{d}-var-name', f'{r}set cls Foo\n{d}::define $cls {{\n    {body}\n}}\nset o [Foo new]\n$o m 1\n')
    add(f'g1-{d}-braced-name', f'{r}{d}::define {{Foo}} {{\n    {body}\n}}\nset o [Foo new]\n$o m 1\n')
    add(f'g1-{d}-quoted-name', f'{r}{d}::define "Foo" {{\n    {body}\n}}\nset o [Foo new]\n$o m 1\n')
    add(f'g1-{d}-two-classes', f'{r}{d}::define A {{\n    method m {{}} {{return a}}\n}}\n{d}::define B {{\n    method m {{}} {{return b}}\n}}\n[A new] m\n[B new] m\n')
    add(f'g1-{d}-same-method-two-classes', f'{r}{d}::define A {{\n    method m {{}} {{return [my m2]}}\n    method m2 {{}} {{return a}}\n}}\n{d}::define B {{\n    method m {{}} {{return [my m2]}}\n    method m2 {{}} {{return b}}\n}}\n')
    add(f'g1-{d}-redefine-extend', f'{r}{d}::define Foo {{\n    method m {{}} {{return 1}}\n}}\n{d}::define Foo {{\n    method m2 {{}} {{return [my m]}}\n}}\n[Foo new] m2\n')
    add(f'g1-{d}-name-only', f'{r}{d}::define Foo\n[Foo new]\n')
    add(f'g1-{d}-empty-body', f'{r}{d}::define Foo {{}}\n[Foo new]\n')
    add(f'g1-{d}-inline-method-after', f'{r}{d}::define Foo {{}}\n{d}::define Foo method m {{}} {{return 1}}\n[Foo new] m\n')
    add(f'g1-{d}-inline-method-missing-class', f'{r}{d}::define Foo method m {{}} {{return 1}}\n')
    add(f'g1-{d}-inline-ctor', f'{r}{d}::define Foo {{}}\n{d}::define Foo constructor {{}} {{set x 1}}\n')
    add(f'g1-{d}-inline-dtor', f'{r}{d}::define Foo {{}}\n{d}::define Foo destructor {{set x $undefinedvar}}\n')
    add(f'g1-{d}-in-proc', f'{r}proc mk {{}} {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\nmk\n')
    add(f'g1-{d}-in-if', f'{r}if {{1}} {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\n[Foo new] m 1\n')
    add(f'g1-{d}-in-catch', f'{r}catch {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\n[Foo new] m 1\n')
    add(f'g1-{d}-in-eval', f'{r}eval {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\n[Foo new] m 1\n')
    add(f'g1-{d}-in-uplevel', f'{r}uplevel #0 {{\n    {d}::define Foo {{\n        {body}\n    }}\n}}\n[Foo new] m 1\n')
    add(f'g1-{d}-in-namespace-eval-uplevel', f'{r}namespace eval ns {{\n    uplevel #0 {{\n        {d}::define Foo {{\n            {body}\n        }}\n    }}\n}}\n[Foo new] m 1\n')

# ---- G2: body features ---------------------------------------------------
feat = {
 'method': 'method m {x} {return [my n $x]}\n    method n {x} {return $x}',
 'method-args': 'method m {a {b 2} args} {return $a$b$args}',
 'method-undef-var': 'method m {} {return $nosuchvar}',
 'method-unused-var': 'method m {} {set unused 1; return 0}',
 'method-my-self': 'method m {} {return [my m2]}\n    method m2 {} {return [self]}',
 'method-my-missing': 'method m {} {return [my missing]}',
 'method-ext-missing': 'method m {} {return 1}',  # footer calls missing
 'ctor': 'constructor {args} {set x 1; my m}\n    method m {} {return 1}',
 'ctor-undef': 'constructor {} {puts $nosuchvar}',
 'dtor': 'destructor {my m}\n    method m {} {return 1}',
 'dtor-undef': 'destructor {puts $nosuchvar}',
 'ctor-then-method-var': 'constructor {} {set ::g 1}\n    method m {} {return $::g}',
 'variable': 'variable v\n    method m {} {return $v}',
 'variable-init': 'variable v 1\n    method m {} {variable v; return $v}',
 'ensemble': 'Ensemble e::sub {a} {return $a}\n    method m {} {return [my e sub 1]}',
 'ensemble2': 'Ensemble e {} {}\n    method m {} {return 1}',
 'clay-set': 'clay set property color red\n    method m {} {return [my clay get property color]}',
 'clay-set-opt': 'clay set option/foo default 1\n    method m {} {return 1}',
 'class-method': 'class_method cm {} {return cm}\n    method m {} {return 1}',
 'self-method': 'self method sm {} {return 1}\n    method m {} {return 1}',
 'self-cm': 'class_method cm {} {return 1}\n    method m {} {return [[self class] cm]}',
 'private': 'private method pm {} {return 1}\n    method m {} {return [my pm]}',
 'export': 'method m {} {return 1}\n    export m',
 'unexport': 'method m {} {return 1}\n    unexport m',
 'forward': 'forward f string length\n    method m {} {return [my f abc]}',
 'filter': 'method flt {} {return [next]}\n    filter flt\n    method m {} {return 1}',
 'mixin': 'method m {} {return 1}\n    mixin ::oo::object',
 'comment-in-body': '# a comment\n    method m {} {return 1}\n    # another',
 'backslash-body': 'method m \\\n        {} {return 1}',
 'unknown-cmd-in-body': 'frobnicate 1 2\n    method m {} {return 1}',
 'proc-in-body': 'method m {} {return 1}\n    set x 1\n    puts $x',
 'foreach-in-body': 'foreach n {a b} {\n        method $n {} {return 1}\n    }',
 'method-computed-name': 'set n m\n    method $n {} {return 1}',
 'prop': 'property p 1\n    method m {} {return 1}',
 'meta-in-body': 'method m {} {return [my meta]}',
 'superclass-base': 'superclass Base\n    method m {} {return [my bm]}',
 'superclass-two': 'superclass Base Base2\n    method m {} {return [my bm][my b2m]}',
 'superclass-abs': 'superclass ::Base\n    method m {} {return [my bm]}',
 'superclass-plain': 'superclass Plain\n    method m {} {return [my pm]}',
 'superclass-missing': 'superclass NoSuch\n    method m {} {return 1}',
 'superclass-self-first': 'method m {} {return [my bm]}\n    superclass Base',
}
def pre(d):
    # a base class of the same family, a second base, and a plain oo class (must exist for superclass tests)
    return (REQ[d] + f'{d}::define Base {{\n    method bm {{}} {{return bm}}\n}}\n{d}::define Base2 {{\n    method b2m {{}} {{return b2}}\n}}\n'
            'oo::class create Plain {\n    method pm {} {return pm}\n}\n')
for d in D:
    for k, b in feat.items():
        txt = pre(d) if k.startswith('superclass') else REQ[d]
        txt += f'{d}::define Foo {{\n    {b}\n}}\nset o [Foo new]\n'
        if k == 'method-ext-missing': txt += '$o missing\n'
        elif 'ensemble' in k: txt += '$o m\n'
        elif k in ('class-method', 'self-method'): txt += '$o m\n'
        else: txt += '$o m\n'
        add(f'g2-{d}-{k}', txt)

# ---- G3: inheritance among families -------------------------------------
add('g3-clay-sub-of-clay', pre('clay') + 'clay::define Sub {\n    superclass Base\n    method m {} {return [my bm]}\n}\n[Sub new] bm\n[Sub new] m\n')
add('g3-clay-sub-calls-missing', pre('clay') + 'clay::define Sub {\n    superclass Base\n    method m {} {return [my missing]}\n}\n')
add('g3-tool-sub-of-tool', pre('tool') + 'tool::define Sub {\n    superclass Base\n    method m {} {return [my bm]}\n}\n[Sub new] bm\n')
add('g3-oo-sub-of-clay', pre('clay') + 'oo::class create Sub {\n    superclass Base\n    method m {} {return [my bm]}\n}\n[Sub new] m\n')
add('g3-oo-sub-of-clay-missing', pre('clay') + 'oo::class create Sub {\n    superclass Base\n    method m {} {return [my missing]}\n}\n')
add('g3-oo-sub-of-tool', pre('tool') + 'oo::class create Sub {\n    superclass Base\n    method m {} {return [my bm]}\n}\n[Sub new] m\n')
add('g3-oo-define-clay-class', pre('clay') + 'oo::define Base {\n    method extra {} {return 1}\n}\n[Base new] extra\n')
add('g3-oo-define-clay-class-inline', pre('clay') + 'oo::define Base method extra {} {return 1}\n[Base new] extra\n')
add('g3-clay-define-plain-class', REQ['clay'] + 'oo::class create Plain {\n    method pm {} {return 1}\n}\nclay::define Plain {\n    method added {} {return 1}\n}\n[Plain new] added\n')
add('g3-tool-define-plain-class', REQ['tool'] + 'oo::class create Plain {\n    method pm {} {return 1}\n}\ntool::define Plain {\n    method added {} {return 1}\n}\n')
add('g3-clay-define-oo-extended', REQ['clay'] + 'clay::define Foo {\n    method m {} {return 1}\n}\noo::define Foo method m2 {} {return [my m]}\n[Foo new] m2\n')
add('g3-three-level', pre('clay') + 'clay::define Mid {\n    superclass Base\n    method mm {} {return [my bm]}\n}\nclay::define Top {\n    superclass Mid\n    method m {} {return [my mm][my bm]}\n}\n[Top new] m\n')
add('g3-mixed-order', REQ['clay'] + 'clay::define A {\n    method am {} {return [my bm]}\n}\nclay::define Base {\n    method bm {} {return 1}\n}\nclay::define B {\n    superclass Base\n}\n')
add('g3-clay-then-tool-super', REQ['clay'] + REQ['tool'] + 'clay::define C {\n    method cm1 {} {return 1}\n}\ntool::define T {\n    superclass C\n    method m {} {return [my cm1]}\n}\n')
add('g3-create-instance', REQ['clay'] + 'clay::define Foo {\n    method m {} {return 1}\n}\nFoo create obj\nobj m\nobj destroy\n')
add('g3-new-with-args', REQ['clay'] + 'clay::define Foo {\n    constructor {a b} {set x $a}\n    method m {} {return 1}\n}\nFoo new 1 2\n')
add('g3-cm-call', REQ['clay'] + 'clay::define Foo {\n    class_method cm {} {return cm}\n}\nFoo cm\nFoo missingcm\n')
add('g3-class-meta-call', REQ['clay'] + 'clay::define Foo {\n    method m {} {return 1}\n}\nFoo clay get x\nFoo meta\n')

# ---- G4: inherited-method probes (every real inherited method must be accepted by `my`) ---
clay_inh = ['clay', 'destroy', 'eval', 'meta', 'variable', 'varname', 'unknown', 'InitializePublic']
tool_inh = ['cget', 'config', 'configure', 'debug_mixinmap', 'destroy', 'event', 'forward', 'graft', 'initialize', 'meta', 'mixin', 'mixinmap', 'morph', 'organ', 'ancestors', 'eval', 'variable', 'varname', 'Config_get', 'Config_set', 'Config_merge', 'Config_triggers', 'DestroyEvent', 'Eval_Script', 'InitializePublic', 'Morph_enter', 'Morph_leave', 'Option_Default', 'Recompute_Mixins', 'ClassPublicApply']
for d, names in (('clay', clay_inh), ('tool', tool_inh)):
    calls = '\n'.join(f'    method call_{n} {{}} {{return [my {n}]}}' for n in names)
    add(f'g4-{d}-inherited-all', f'{REQ[d]}{d}::define Foo {{\n    method m {{}} {{return 1}}\n{calls}\n}}\n')
    add(f'g4-{d}-inherited-typo', f'{REQ[d]}{d}::define Foo {{\n    method m {{}} {{return [my typo_nosuch]}}\n}}\n')
    add(f'g4-{d}-inherited-via-sub', f'{REQ[d]}{d}::define Base {{\n    method bm {{}} {{return 1}}\n}}\n{d}::define Foo {{\n    superclass Base\n    method m {{}} {{return [my bm][my {names[0]}]}}\n}}\n')
    add(f'g4-{d}-ext-obj-calls', f'{REQ[d]}{d}::define Foo {{\n    method m {{}} {{return 1}}\n}}\nset o [Foo new]\n$o {names[0]}\n$o destroy\n$o nosuch\n')
add('g4-clay-my-clay-get', REQ['clay'] + 'clay::define Foo {\n    clay set property color red\n    method m {} {return [my clay get property color]}\n    method n {} {my clay set property color blue}\n}\n')
add('g4-tool-my-cget', REQ['tool'] + 'tool::define Foo {\n    option color {default red}\n    method m {} {return [my cget color]}\n    method n {} {my configure -color blue}\n}\n')
add('g4-tool-option-forms', REQ['tool'] + 'tool::define Foo {\n    option color {default red}\n    option size {default 3}\n    property pp 1\n    variable vv 2\n    method m {} {return $vv}\n    constructor {} {my configurelist {}}\n}\n')
add('g4-tool-meta-forms', REQ['tool'] + 'tool::define Foo {\n    meta set info x y\n    method m {} {return [my meta]}\n}\n')
add('g4-tool-option-class-forms', REQ['tool'] + 'tool::define Foo {\n    option_class opt {widget entry}\n    method m {} {return 1}\n}\n')
add('g4-tool-mixin', REQ['tool'] + 'tool::define Foo {\n    mixin ::tool::object\n    method m {} {return 1}\n}\n')
add('g4-tool-action', REQ['tool'] + 'tool::define Foo {\n    method action {} {return 1}\n    method m {} {return [my action]}\n}\n')
add('g4-tool-delegate', REQ['tool'] + 'tool::define Foo {\n    destructor {set x 1}\n    constructor {} {}\n    method m {} {}\n}\n')

# ---- G5: call styles -----------------------------------------------------
for d in D:
    r = REQ[d]; B = 'method m {} {return 1}'
    add(f'g5-{d}-alias-interp', f'{r}interp alias {{}} mydef {{}} ::{d}::define\nmydef Foo {{\n    {B}\n}}\n[Foo new] m\n')
    add(f'g5-{d}-alias-interp-ns', f'{r}namespace eval ns {{\n    interp alias {{}} mydef {{}} ::{d}::define\n    mydef Foo {{\n        {B}\n    }}\n}}\n')
    add(f'g5-{d}-alias-proc', f'{r}proc mydef {{args}} {{::{d}::define {{*}}$args}}\nmydef Foo {{\n    {B}\n}}\n[Foo new] m\n')
    add(f'g5-{d}-alias-var', f'{r}set d ::{d}::define\n$d Foo {{\n    {B}\n}}\n[Foo new] m\n')
    add(f'g5-{d}-alias-list', f'{r}set d [list ::{d}::define]\n{{*}}$d Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-expand-args', f'{r}set a [list Foo {{{B}}}]\n{d}::define {{*}}$a\n[Foo new] m\n')
    add(f'g5-{d}-computed-cmd', f'{r}set pkg {d}\n${{pkg}}::define Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-namespace-import', f'{r}namespace eval ::{d} {{namespace export define}}\nnamespace import ::{d}::define\ndefine Foo {{\n    {B}\n}}\n[Foo new] m\n')
    add(f'g5-{d}-namespace-import-ns', f'{r}namespace eval ::{d} {{namespace export define}}\nnamespace eval ns {{\n    namespace import ::{d}::define\n    define Foo {{\n        {B}\n    }}\n    [Foo new] m\n}}\n')
    add(f'g5-{d}-namespace-path', f'{r}namespace eval ns {{\n    namespace path ::{d}\n    define Foo {{\n        {B}\n    }}\n}}\n')
    add(f'g5-{d}-namespace-eval-in-clay', f'{r}namespace eval ::{d} {{\n    define Foo {{\n        {B}\n    }}\n}}\n')
    add(f'g5-{d}-namespace-inscope', f'{r}namespace inscope ::{d} {{define Foo {{{B}}}}}\n')
    add(f'g5-{d}-apply', f'{r}apply {{{{}} {{\n    {d}::define Foo {{\n        {B}\n    }}\n}}}}\n')
    add(f'g5-{d}-subst-name', f'{r}set ns ::ns\nnamespace eval $ns {{}}\n{d}::define ${{ns}}::Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-body-var', f'{r}set body {{{B}}}\n{d}::define Foo $body\n[Foo new] m\n')
    add(f'g5-{d}-body-quoted', f'{r}{d}::define Foo "{B}"\n')
    add(f'g5-{d}-foreach-names', f'{r}foreach c {{A B}} {{\n    {d}::define $c {{\n        {B}\n    }}\n}}\n')
    add(f'g5-{d}-proc-wrapper-factory', f'{r}proc mk {{name}} {{\n    {d}::define $name {{\n        {B}\n    }}\n    return $name\n}}\nmk Foo\n')
    add(f'g5-{d}-arity-none', f'{r}{d}::define\n')
    add(f'g5-{d}-arity-name-only', f'{r}{d}::define Foo\n')
    add(f'g5-{d}-arity-extra', f'{r}{d}::define Foo {{}} {{}}\n')
    add(f'g5-{d}-arity-extra2', f'{r}{d}::define Foo a b c d e f\n')
    add(f'g5-{d}-arity-method-noargs', f'{r}{d}::define Foo {{}}\n{d}::define Foo method\n')
    add(f'g5-{d}-arity-method-name-only', f'{r}{d}::define Foo {{}}\n{d}::define Foo method m\n')
    add(f'g5-{d}-arity-method-short', f'{r}{d}::define Foo {{}}\n{d}::define Foo method m {{}}\n')
    add(f'g5-{d}-arity-ctor-short', f'{r}{d}::define Foo {{}}\n{d}::define Foo constructor\n')
    add(f'g5-{d}-class-then-use-before-def', f'{r}[Foo new]\n{d}::define Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-redefine-class-twice-method', f'{r}{d}::define Foo {{\n    {B}\n}}\n{d}::define Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-fully-qualified-sub', f'{r}{d}::define ::a::b::C {{\n    {B}\n}}\n[::a::b::C new] m\n')
    add(f'g5-{d}-name-with-spaces', f'{r}{d}::define "My Class" {{\n    {B}\n}}\n')
    add(f'g5-{d}-name-leading-colons-single', f'{r}{d}::define :Foo {{\n    {B}\n}}\n')
    add(f'g5-{d}-after-callback', f'{r}{d}::define Foo {{\n    method run {{}} {{after 0 [namespace code [list my cb]]}}\n    method cb {{}} {{return 1}}\n}}\n')
    add(f'g5-{d}-trace-callback', f'{r}{d}::define Foo {{\n    method run {{}} {{trace add variable ::x write [namespace code [list my cb]]}}\n    method cb {{args}} {{return 1}}\n}}\n')
    add(f'g5-{d}-socket-callback', f'{r}{d}::define Foo {{\n    method run {{}} {{socket -server [namespace code [list my connect]] 0}}\n    method connect {{sock ip port}} {{return 1}}\n}}\n')
    add(f'g5-{d}-callback-missing', f'{r}{d}::define Foo {{\n    method run {{}} {{after 0 [namespace code [list my nosuch]]}}\n}}\n')

# ---- G6: package presence ------------------------------------------------
B = 'method m {} {return 1}'
add('g6-clay-nopackage', f'clay::define Foo {{\n    {B}\n}}\n[Foo new] m\n')
add('g6-tool-nopackage', f'tool::define Foo {{\n    {B}\n}}\n[Foo new] m\n')
add('g6-clay-with-tool-pkg', f'package require tool\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-tool-with-clay-pkg', f'package require clay\ntool::define Foo {{\n    {B}\n}}\n')
add('g6-clay-version', f'package require clay 0.8\nclay::define Foo {{\n    {B}\n}}\n[Foo new] m\n')
add('g6-tool-version', f'package require tool 0.5\ntool::define Foo {{\n    {B}\n}}\n')
add('g6-clay-require-in-ns', f'namespace eval ns {{\n    package require clay\n    clay::define Foo {{\n        {B}\n    }}\n}}\n')
add('g6-clay-require-in-catch', f'catch {{package require clay}}\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-clay-require-after', f'clay::define Foo {{\n    {B}\n}}\npackage require clay\n')
add('g6-clay-require-nonexistent-ver', f'package require clay 99\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-clay-require-other-pkg', f'package require oo::dialect\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-tcl-only', f'package require Tcl 8.6\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-tclOO-only', f'package require TclOO\nclay::define Foo {{\n    {B}\n}}\n')
add('g6-oo-plain-no-pkg', 'oo::class create Foo {\n    method m {} {return 1}\n}\n[Foo new] m\n')
add('g6-dialect-create-definer', 'package require oo::dialect\noo::dialect::create ::mydef\nmydef::define Foo {\n    method m {} {return 1}\n}\n')
add('g6-oo-dialect-clay-style', 'package require clay\nnamespace eval ::mydia {\n    ::clay::dialect::create ::mydia\n}\n')
add('g6-clay-dialect-comment', '# tcl-dialect: tcl9.0\npackage require clay\nclay::define Foo {\n    method m {} {return 1}\n}\n')
add('g6-clay-dialect-84', '# tcl-dialect: tcl8.4\npackage require clay\nclay::define Foo {\n    method m {} {return 1}\n}\n')
add('g6-clay-dialect-85', '# tcl-dialect: tcl8.5\npackage require clay\nclay::define Foo {\n    method m {} {return 1}\n}\n')
add('g6-clay-dialect-90', '# tcl-dialect: tcl9.0\npackage require clay\nclay::define Foo {\n    method m {} {return 1}\n}\n[Foo new] m\n')

# ---- G7: shadows / user-defined `define` ---------------------------------
for d in D:
    r = REQ[d]; B = 'method m {} {return 1}'
    add(f'g7-{d}-local-proc-in-ns', f'{r}namespace eval ::audit {{\n    namespace eval {d} {{\n        proc define args {{return local}}\n    }}\n    {d}::define Ghost {{\n        {B}\n    }}\n    ::{d}::define Real {{\n        {B}\n    }}\n}}\n')
    add(f'g7-{d}-global-proc-define', f'{r}proc define {{name body}} {{return $name}}\ndefine Ghost {{\n    {B}\n}}\n{d}::define Real {{\n    {B}\n}}\n')
    add(f'g7-{d}-ns-proc-define', f'{r}namespace eval foo {{\n    proc define {{name body}} {{return $name}}\n    define Ghost {{\n        {B}\n    }}\n}}\n{d}::define Real {{\n    {B}\n}}\n')
    add(f'g7-{d}-ns-proc-define-qualified', f'{r}namespace eval foo {{\n    proc define {{name body}} {{return $name}}\n}}\nfoo::define Ghost {{\n    {B}\n}}\n')
    add(f'g7-{d}-replace-global', f'{r}{d}::define Existing {{\n    {B}\n}}\nproc ::{d}::define args {{return replacement}}\n::{d}::define Ghost {{\n    {B}\n}}\n')
    add(f'g7-{d}-replace-rename', f'{r}{d}::define Existing {{\n    {B}\n}}\nrename ::{d}::define ::{d}::define_orig\nproc ::{d}::define {{n b}} {{return [::{d}::define_orig $n $b]}}\n{d}::define Wrapped {{\n    {B}\n}}\n')
    add(f'g7-{d}-rename-away', f'{r}rename ::{d}::define ::mydef\nmydef Foo {{\n    {B}\n}}\n{d}::define Bar {{\n    {B}\n}}\n')
    add(f'g7-{d}-rename-delete', f'{r}{d}::define Existing {{\n    {B}\n}}\nrename ::{d}::define {{}}\n{d}::define Ghost {{\n    {B}\n}}\n')
    add(f'g7-{d}-interp-alias-replace', f'{r}proc mine {{args}} {{return mine}}\ninterp alias {{}} ::{d}::define {{}} mine\n::{d}::define Ghost {{\n    {B}\n}}\n')
    add(f'g7-{d}-relative-shadow-in-ns', f'{r}namespace eval foo {{\n    namespace eval {d} {{\n        proc define {{n b}} {{return $n}}\n    }}\n    {d}::define Ghost {{\n        {B}\n    }}\n}}\n')
    add(f'g7-{d}-relative-no-shadow-in-ns', f'{r}namespace eval foo {{\n    namespace eval {d} {{}}\n    {d}::define Real {{\n        {B}\n    }}\n}}\n')
    add(f'g7-{d}-oo-class-named-define', f'{r}oo::class create define {{\n    method m {{}} {{return 1}}\n}}\n{d}::define Real {{\n    {B}\n}}\n[define new] m\n')
    add(f'g7-{d}-oo-class-named-define-in-ns', f'{r}namespace eval foo {{\n    oo::class create define {{\n        method m {{}} {{return 1}}\n    }}\n    [define new] m\n}}\n')
    add(f'g7-{d}-user-ns-same-name', f'{r}namespace eval user {{\n    namespace eval {d} {{\n        proc define {{n b}} {{ {d}::define $n $b }}\n    }}\n}}\nuser::{d}::define Foo {{\n    {B}\n}}\n')
    add(f'g7-{d}-proc-override-after-use', f'{r}{d}::define A {{\n    {B}\n}}\nproc ::{d}::define args {{return x}}\n{d}::define B {{\n    {B}\n}}\n')
    add(f'g7-{d}-proc-override-before-use-in-proc', f'{r}proc ::{d}::define {{n b}} {{return x}}\nproc mk {{}} {{\n    {d}::define Foo {{\n        {B}\n    }}\n}}\n')
    add(f'g7-{d}-namespace-eval-defines-define', f'{r}namespace eval ::{d} {{\n    proc define {{n b}} {{return x}}\n}}\n{d}::define Foo {{\n    {B}\n}}\n')
    add(f'g7-{d}-proc-define-then-ns-use', f'{r}proc define {{n b}} {{return x}}\nnamespace eval ns {{\n    define Foo {{\n        {B}\n    }}\n}}\n')
    add(f'g7-{d}-ns-import-user-define', f'namespace eval u {{\n    proc define {{n b}} {{return $n}}\n    namespace export define\n}}\nnamespace import u::define\ndefine Foo {{\n    {B}\n}}\n')
    add(f'g7-{d}-imported-then-shadowed', f'{r}namespace eval ::{d} {{namespace export define}}\nnamespace import ::{d}::define\nproc define {{n b}} {{return $n}}\ndefine Foo {{\n    {B}\n}}\n')
add('g7-user-define-with-oo-body', 'proc define {name body} {return $name}\ndefine Foo {\n    method m {} {return 1}\n}\n')
add('g7-user-oo-define-shadow', 'proc oo::define {args} {return x}\noo::class create Foo {}\noo::define Foo {\n    method m {} {return 1}\n}\n')
add('g7-user-oo-class-shadow-clay', 'package require clay\nproc clay::define {n b} {return x}\nclay::define Foo {\n    method m {} {return 1}\n}\n')

# ---- G8: plain TclOO controls --------------------------------------------
oo = {
 'class-create': 'oo::class create Foo {\n    method m {} {return [my n]}\n    method n {} {return 1}\n}\n[Foo new] m\nFoo create o\no m\n',
 'class-create-abs': 'oo::class create ::Foo {\n    method m {} {return 1}\n}\n[::Foo new] m\n',
 'class-create-ns': 'namespace eval ns {\n    oo::class create Foo {\n        method m {} {return 1}\n    }\n    [Foo new] m\n}\n',
 'class-create-ns-abs': 'namespace eval ns {\n    oo::class create ::other::Foo {\n        method m {} {return 1}\n    }\n}\n',
 'class-create-super': 'oo::class create Base {\n    method bm {} {return 1}\n}\noo::class create Foo {\n    superclass Base\n    method m {} {return [my bm]}\n}\n[Foo new] m\n',
 'class-create-ctor-dtor': 'oo::class create Foo {\n    constructor {args} {set x 1; my m}\n    destructor {my m}\n    method m {} {return 1}\n}\n',
 'class-create-ctor-undef': 'oo::class create Foo {\n    constructor {} {puts $nosuchvar}\n    destructor {puts $nosuchvar2}\n    method m {} {puts $nosuchvar3}\n}\n',
 'class-create-self': 'oo::class create Foo {\n    self method sm {} {return 1}\n    method m {} {return 1}\n}\nFoo sm\n',
 'class-create-var': 'oo::class create Foo {\n    variable v\n    method m {} {return $v}\n    method n {} {set v 1}\n}\n',
 'class-create-forward': 'oo::class create Foo {\n    forward f string length\n    method m {} {return [my f abc]}\n}\n',
 'class-create-filter': 'oo::class create Foo {\n    method f {args} {next {*}$args}\n    filter f\n    method m {} {return 1}\n}\n',
 'class-create-mixin': 'oo::class create Mx {\n    method mxm {} {return 1}\n}\noo::class create Foo {\n    mixin Mx\n    method m {} {return [my mxm]}\n}\n',
 'class-create-export': 'oo::class create Foo {\n    method m {} {return 1}\n    export m\n    unexport m\n}\n',
 'class-create-missing': 'oo::class create Foo {\n    method m {} {return [my missing]}\n}\n[Foo new] nosuch\n',
 'class-create-callbacks': 'oo::class create Foo {\n    method run {} {after 0 [namespace code [list my cb]]}\n    method cb {} {return 1}\n}\n',
 'class-create-callback-missing': 'oo::class create Foo {\n    method run {} {after 0 [namespace code [list my nosuch]]}\n}\n',
 'define-script': 'oo::class create Foo {}\noo::define Foo {\n    method m {} {return 1}\n}\n[Foo new] m\n',
 'define-inline-method': 'oo::class create Foo {}\noo::define Foo method m {} {return 1}\n[Foo new] m\n',
 'define-inline-ctor': 'oo::class create Foo {}\noo::define Foo constructor {a} {set x $a}\n',
 'define-inline-dtor': 'oo::class create Foo {}\noo::define Foo destructor {set x $undefinedvar}\n',
 'define-inline-dtor-var': 'oo::class create Foo {}\noo::define Foo constructor {} {set ::g 1}\noo::define Foo destructor {puts $::g}\n',
 'define-inline-self': 'oo::class create Foo {}\noo::define Foo self method sm {} {return 1}\nFoo sm\n',
 'define-inline-superclass': 'oo::class create Base {\n    method bm {} {}\n}\noo::class create Foo {}\noo::define Foo superclass Base\n[Foo new] bm\n',
 'define-inline-forward': 'oo::class create Foo {}\noo::define Foo forward f string length\n',
 'define-inline-export': 'oo::class create Foo {\n    method m {} {}\n}\noo::define Foo export m\n',
 'define-inline-private': 'oo::class create Foo {}\noo::define Foo private method pm {} {return 1}\n',
 'define-private-script': 'oo::class create Foo {}\noo::define Foo private {\n    method pm {} {return 1}\n}\n',
 'define-initialise': 'oo::class create Foo {}\noo::define Foo initialise {set x 1}\n',
 'define-initialize-body': 'oo::class create Foo {\n    initialise {variable counter 0}\n}\n',
 'define-classmethod': 'oo::class create Foo {}\noo::define Foo classmethod cm {} {return 1}\n',
 'define-self-script': 'oo::class create Foo {}\noo::define Foo self {\n    method sm {} {return 1}\n}\nFoo sm\n',
 'define-script-with-ns': 'namespace eval ns {\n    oo::class create Foo {}\n    oo::define Foo {\n        method m {} {return 1}\n    }\n}\n',
 'define-abs-name': 'oo::class create ::Foo {}\noo::define ::Foo {\n    method m {} {return 1}\n}\n',
 'define-unknown-class': 'oo::define Nosuch {\n    method m {} {return 1}\n}\n',
 'define-var-class': 'set c Foo\noo::class create $c {}\noo::define $c {\n    method m {} {return 1}\n}\n',
 'define-property': 'oo::class create Foo {}\noo::define Foo {\n    property p\n}\n',
 'objdefine-method': 'oo::object create obj\noo::objdefine obj method m {} {return 1}\nobj m\n',
 'objdefine-script': 'oo::object create obj\noo::objdefine obj {\n    method m {} {return 1}\n}\nobj m\n',
 'objdefine-ctor': 'oo::class create Foo {}\nFoo create o\noo::objdefine o {\n    method m {} {return [my x]}\n}\n',
 'object-self-method': 'oo::object create obj\noo::objdefine obj {\n    method m {} {return [self]}\n}\n',
 'class-new-anon': 'set c [oo::class new]\noo::define $c method m {} {return 1}\n',
 'class-create-in-proc': 'proc mk {} {\n    oo::class create Foo {\n        method m {} {return 1}\n    }\n}\nmk\n',
 'class-create-dynamic-name': 'foreach n {A B} {\n    oo::class create $n {\n        method m {} {return 1}\n    }\n}\n',
 'class-create-two-same-method': 'oo::class create A {\n    method m {} {return [my m2]}\n    method m2 {} {return a}\n}\noo::class create B {\n    method m {} {return [my m2]}\n    method m2 {} {return b}\n}\n',
 'class-create-redefine': 'oo::class create Foo {\n    method m {} {return 1}\n}\noo::define Foo method m2 {} {return [my m]}\n',
 'class-create-nested-define': 'oo::class create Foo {\n    method m {} {oo::define [self class] method added {} {return 1}}\n}\n',
 'class-create-metaclass': 'oo::class create Meta {\n    superclass oo::class\n    method mm {} {return 1}\n}\nMeta create Foo {\n    method m {} {return 1}\n}\n',
 'class-create-srcname-named-clay': 'oo::class create clay {\n    method m {} {return 1}\n}\n[clay new] m\n',
 'class-create-named-tool': 'oo::class create tool {\n    method m {} {return 1}\n}\n',
 'class-create-ns-clay-define-name': 'namespace eval clay {\n    oo::class create define {\n        method m {} {return 1}\n    }\n}\n',
}
for k, v in oo.items(): add(f'g8-oo-{k}', v)

# ---- G9: mixed: files with both families / tcllib-like usage -------------
add('g9-clay-and-oo-same-file', 'package require clay\noo::class create P {\n    method pm {} {return 1}\n}\nclay::define C {\n    method cm {} {return 1}\n}\n[P new] pm\n[C new] cm\n')
add('g9-clay-and-tool-same-file', 'package require clay\npackage require tool\nclay::define C {\n    method m {} {return 1}\n}\ntool::define T {\n    method m {} {return 1}\n}\n[C new] m\n[T new] m\n')
add('g9-same-class-name-two-ns', 'package require clay\nnamespace eval a {\n    clay::define Foo {\n        method m {} {return a}\n    }\n}\nnamespace eval b {\n    clay::define Foo {\n        method m {} {return b}\n    }\n}\n[a::Foo new] m\n[b::Foo new] m\n')
add('g9-class-in-ns-method-calls-ns-proc', 'package require clay\nnamespace eval ns {\n    proc helper {} {return 1}\n    clay::define Foo {\n        method m {} {return [helper]}\n    }\n}\n')
add('g9-method-calls-undefined-proc', 'package require clay\nclay::define Foo {\n    method m {} {return [nosuchproc 1]}\n}\n')
add('g9-method-uses-namespace-vars', 'package require clay\nnamespace eval ns {\n    variable counter 0\n    clay::define Foo {\n        method m {} {variable counter; incr counter}\n    }\n}\n')
add('g9-method-uses-my-variable', 'package require clay\nclay::define Foo {\n    method m {} {my variable v; set v 1; return $v}\n}\n')
add('g9-method-returns-self-new', 'package require clay\nclay::define Foo {\n    method m {} {return [[self class] new]}\n    method n {} {return [[self class] create x]}\n}\n')
add('g9-method-next', 'package require clay\nclay::define Base {\n    method m {} {return 1}\n}\nclay::define Foo {\n    superclass Base\n    method m {} {return [next]}\n}\n')
add('g9-class-method-calls-class', 'package require clay\nclay::define Foo {\n    class_method make {} {return [my new]}\n    method m {} {return 1}\n}\n')
add('g9-uplevel-in-method', 'package require clay\nclay::define Foo {\n    method m {} {uplevel 1 {set x 1}}\n}\n')
add('g9-namespace-code-ref', 'package require clay\nclay::define Foo {\n    method m {} {return 1}\n    method go {} {after 0 [namespace code [list my m]]}\n}\n')
add('g9-lambda-in-method', 'package require clay\nclay::define Foo {\n    method m {} {return 1}\n    method go {} {foreach x {1 2} {my m}}\n}\n')
add('g9-switch-in-method', 'package require clay\nclay::define Foo {\n    method m {a} {switch $a {x {my n} default {my missing}}}\n    method n {} {return 1}\n}\n')
add('g9-method-name-keyword', 'package require clay\nclay::define Foo {\n    method set {} {return 1}\n    method if {} {return 1}\n    method define {} {return 1}\n}\n')
add('g9-method-name-define', 'package require clay\nclay::define Foo {\n    method define {} {return 1}\n}\nclay::define Bar {\n    method m {} {return [[Foo new] define]}\n}\n')
add('g9-method-name-define-oo', 'oo::class create Foo {\n    method define {} {return 1}\n    method m {} {return [my define]}\n}\n')
add('g9-class-named-clay-define-body', 'package require clay\nclay::define define {\n    method m {} {return 1}\n}\n[define new] m\n')
add('g9-class-named-method', 'package require clay\nclay::define method {\n    method m {} {return 1}\n}\n')
add('g9-unicode-name', 'package require clay\nclay::define Café {\n    method m {} {return 1}\n}\n')
add('g9-crlf', 'package require clay\r\nclay::define Foo {\r\n    method m {} {return 1}\r\n}\r\n')
add('g9-tabs', 'package require clay\nclay::define Foo {\n\tmethod m {} {return 1}\n}\n')
add('g9-semicolons', 'package require clay; clay::define Foo {method m {} {return 1}; method n {} {return 2}}; [Foo new] m\n')
add('g9-one-line-class', 'package require clay\nclay::define Foo {method m {} {my n}; method n {} {return 1}}\n')
add('g9-class-before-package', 'clay::define Foo {method m {} {return 1}}\npackage require clay\n')

for name, text in F.items():
    dd = os.path.join(root, name)
    os.makedirs(dd)
    open(os.path.join(dd, 'f.tcl'), 'w', newline='').write(text)
print(len(F), 'fixtures')
