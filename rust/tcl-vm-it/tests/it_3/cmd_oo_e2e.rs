// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! End-to-end `TclOO` tests for the bytecode VM.
//!
//! Every expectation is the output of the same script under a locally-built
//! **tclsh 9.0.4** (the truth oracle): classes, methods, inheritance (`next`),
//! `self`/`my`, constructors/destructors, `oo::define`/`oo::objdefine`, and the
//! `info object`/`info class` introspection subset.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_vm::CompileService;

#[derive(Clone)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The suite's release: the default VM's Tcl 9.0.
const RELEASE: tcl_dialect::TclVersion = tcl_dialect::TclVersion::V9_0;

/// Compile and run `src`; return `(ok, result-string, captured-stdout)`.
fn run(src: &str) -> (bool, String, String) {
    // A unit compiled without a Tcl version selects no native plan, so the
    // script is compiled for the release it runs on.
    let profile = tcl_registry::model::ingress::resolve_environment(RELEASE.dialect_profile_name())
        .analyser_profile();
    let service = BytecodeCompileService::for_profile(profile);
    let asm = tcl_vm::CompileService::compile_for_profile(&service, src, profile)
        .expect("test script compiles for its selected profile");

    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm =
        tcl_vm::test_support::native_vm_for_release(RELEASE, Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(service));
    let completion = vm.run_module(&asm);

    let out = String::from_utf8(buf.borrow().clone()).expect("utf-8 output");
    (
        completion.code.is_ok(),
        completion.result.to_str().to_string(),
        out,
    )
}

/// Compile a self-contained module, then run it in a VM with no runtime
/// `CompileService`. Used to prove bodyless OO forwards do not compile a fake
/// procedure body during definition or invocation.
fn run_without_compiler(src: &str) -> (bool, String) {
    let module = BytecodeCompileService::default()
        .compile(src)
        .expect("self-contained module compiles");
    let mut vm = tcl_vm::test_support::native_vm();
    let completion = vm.run_module(&module);
    (
        completion.code.is_ok(),
        completion.result.to_str().to_string(),
    )
}

/// The trimmed result string of a script expected to succeed.
fn result(src: &str) -> String {
    let (ok, res, _) = run(src);
    assert!(ok, "script errored: {res}");
    res
}

// Classes, methods, construction

#[test]
fn basic_class_and_method() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> generic
    assert_eq!(
        result(
            "oo::class create Animal { method speak {} { return generic } }; [Animal new] speak"
        ),
        "generic"
    );
}

/// TIP 500 private instance variables (#1933).
///
/// This is upstream Tcl 9.0.4 `var.test` **var-29.3** transcribed, with its
/// `-result` verbatim: a private variable reads back, rejects a write and an
/// unset because it is a constant, answers `info constant`, and is listed by a
/// method that does not itself reference it.
#[test]
fn private_instance_variable_on_a_class_matches_var_29_3() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0, and upstream var.test's own -result.
    assert_eq!(
        result(concat!(
            "oo::class create Parent; ",
            "oo::class create C { superclass Parent; private variable X; ",
            "constructor {} { const X 123 }; ",
            "method checkRead {} { return $X }; ",
            "method checkWrite {} { list [catch { set X abc } msg] $msg }; ",
            "method checkUnset {} { list [catch { unset X } msg] $msg }; ",
            "method checkProbe {} { info constant X }; ",
            "method checkList {} { info consts } }; ",
            "set c [C new]; ",
            "list [$c checkRead] [$c checkWrite] [$c checkUnset] \
             [$c checkProbe] [$c checkList]"
        )),
        concat!(
            "123 {1 {can't set \"X\": variable is a constant}} ",
            "{1 {can't unset \"X\": variable is a constant}} 1 X"
        ),
    );
}

/// Upstream `var.test` **var-29.6**: the same contract for a *per-object*
/// private declared through `oo::objdefine`, where the declaring provider is
/// the object itself rather than a class.
#[test]
fn private_instance_variable_on_an_object_matches_var_29_6() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0, and upstream var.test's own -result.
    assert_eq!(
        result(concat!(
            "set c [oo::object create Instance]; ",
            "oo::objdefine $c { private variable X; ",
            "method init {} { const X 123 }; ",
            "method checkRead {} { return $X }; ",
            "method checkWrite {} { list [catch { set X abc } msg] $msg }; ",
            "method checkUnset {} { list [catch { unset X } msg] $msg }; ",
            "method checkProbe {} { info constant X }; ",
            "method checkList {} { info consts } }; ",
            "$c init; ",
            "list [$c checkRead] [$c checkWrite] [$c checkUnset] \
             [$c checkProbe] [$c checkList]"
        )),
        concat!(
            "123 {1 {can't set \"X\": variable is a constant}} ",
            "{1 {can't unset \"X\": variable is a constant}} 1 X"
        ),
    );
}

/// The point of mangling the storage name: two classes in one hierarchy may
/// each declare a private `X` without sharing a slot.
///
/// Without the per-provider storage this collapses to one variable and the
/// derived constructor's write is visible from the base's method — which is
/// why the assertion reads both back rather than only checking that the
/// declaration was accepted.
#[test]
fn same_named_private_variables_do_not_collide_across_a_hierarchy() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0: `base derived P`
    assert_eq!(
        result(concat!(
            "oo::class create Base { private variable X; variable pub; ",
            "constructor {} {set X base; set pub P}; ",
            "method bx {} {return $X}; method bpub {} {return $pub} }; ",
            "oo::class create Derived { superclass Base; private variable X; ",
            "constructor {} {next; set X derived}; method dx {} {return $X} }; ",
            "set o [Derived new]; list [$o bx] [$o dx] [$o bpub]"
        )),
        "base derived P",
    );
    // The two privates occupy distinct mangled slots in the object namespace
    // while the public declaration keeps its plain name. The creation ids are
    // implementation-specific, so match the shape rather than the numbers.
    // tclsh 9.0.4: `{::oo::Obj24::20 : X} {::oo::Obj24::22 : X} ::oo::Obj24::pub`
    let (_, vars, _) = run(concat!(
        "oo::class create B2 { private variable X; variable pub; ",
        "constructor {} {set X b; set pub P} }; ",
        "oo::class create D2 { superclass B2; private variable X; ",
        "constructor {} {next; set X d} }; ",
        "set o [D2 new]; ",
        "lsort [info vars [info object namespace $o]::*]"
    ));
    let mangled: Vec<&str> = vars.split('{').filter(|p| p.contains(" : X")).collect();
    assert_eq!(mangled.len(), 2, "two distinct private slots: {vars}");
    assert!(
        vars.ends_with("::pub"),
        "public keeps its plain name: {vars}"
    );
}

/// `info class|object variables` hides privates; the `-private` form reports
/// only them.
#[test]
fn info_variables_separates_public_and_private_declarations() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0: `pub X {} Y`
    assert_eq!(
        result(concat!(
            "oo::class create K { variable pub; private variable X }; ",
            "set o [oo::object create Inst]; ",
            "oo::objdefine $o { private variable Y }; ",
            "list [info class variables K] [info class variables K -private] ",
            "[info object variables $o] [info object variables $o -private]"
        )),
        "pub X {} Y",
    );
}

/// `variable` is a `TclOO` *slot*, not an accumulator: a leading `-set`,
/// `-append`, `-remove` or `-clear` selects the operation.
///
/// Its default for bare names is `-append`, which is what makes a second
/// `variable` call add rather than replace — and which differs from the TIP
/// 558 property slots, whose default is `-set`. The private form shares the
/// same slot machinery.
#[test]
fn variable_declarations_honour_slot_operations() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0, one row per operation.
    for (body, expect) in [
        ("variable a b; variable c", "a b c"),      // bare names append
        ("variable a b; variable -set c d", "c d"), // -set replaces
        ("variable a; variable -append b", "a b"),
        ("variable a b c; variable -remove b", "a c"),
        ("variable a b; variable -clear", ""),
        ("variable a; variable a", "a"), // duplicates collapse
    ] {
        assert_eq!(
            result(&format!(
                "oo::class create C {{ {body} }}; info class variables C"
            )),
            expect,
            "public slot op in `{body}`",
        );
    }
    // The private slot answers the same way through `-private`.
    // tclsh 9.0.4 / 9.1b0: `{}` then `a c`
    assert_eq!(
        result(concat!(
            "oo::class create C { private variable a b; private variable -clear }; ",
            "oo::class create D { private variable a b c; private variable -remove b }; ",
            "list [info class variables C -private] [info class variables D -private]"
        )),
        "{} {a c}",
    );
}

/// TIP 500's block form: a lone argument to `private` is a definition
/// *script*, so the declarations inside it are private.
#[test]
fn private_block_form_declares_privately() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0: `1 X {}`
    assert_eq!(
        result(concat!(
            "oo::class create C { private { variable X }; ",
            "constructor {} {set X 1}; method g {} {return $X} }; ",
            "list [[C new] g] [info class variables C -private] ",
            "[info class variables C]"
        )),
        "1 X {}",
    );
}

/// `my variable` and `my varname` must reach the same slot ordinary `$X`
/// access does.
///
/// Targeting the unmangled `{ns}::X` instead would let `my variable X`
/// replace the private mapping with a public one, and `my varname X` hand
/// back a path to a different variable — so this reads the value back through
/// both routes rather than only checking that they succeed.
#[test]
fn my_variable_and_varname_reach_a_private_slot() {
    crate::install_surfaces();
    // tclsh 9.0.4 / 9.1b0: `priv priv`
    assert_eq!(
        result(concat!(
            "oo::class create C { private variable X; ",
            "constructor {} {set X priv}; ",
            "method viaLink {} {my variable X; return $X}; ",
            "method viaName {} {set n [my varname X]; return [set $n]} }; ",
            "set o [C new]; list [$o viaLink] [$o viaName]"
        )),
        "priv priv",
    );
    // The name `my varname` reports is the mangled slot. The creation id is
    // implementation-specific, so match the shape.
    // tclsh 9.0.4: `::oo::Obj22::20 : X`
    let (_, name, _) = run(concat!(
        "oo::class create C { private variable X; ",
        "constructor {} {set X priv}; method n {} {my varname X} }; ",
        "[C new] n"
    ));
    assert!(
        name.ends_with(" : X") && name.contains("::oo::"),
        "mangled private slot, got {name}"
    );
}

#[test]
fn class_method_bodies_compile_per_object_private_namespace() {
    crate::install_surfaces();
    // Tcl 9.0.4 resolves unqualified method commands in each object's private
    // namespace. One class body therefore needs distinct admitted bytecode for
    // objects whose local command tables differ; nested procs inherit the same
    // exact namespace.
    assert_eq!(
        result(
            "oo::class create C {\
                 method mutate {value} {append value X};\
                 method maker {} {proc nested {} {namespace current}; nested}\
             };\
             set a [C new]; set b [C new];\
             set ans [info object namespace $a];\
             set bns [info object namespace $b];\
             namespace eval $ans {proc append args {return LOCAL}};\
             list [$a mutate A] [$b mutate A] \
                  [expr {[$a maker] eq $ans}] [expr {[$b maker] eq $bns}] \
                  [expr {$ans ne $bns}]"
        ),
        "LOCAL AX 1 1 1"
    );
}

#[test]
fn tcl_oo_package_and_version_vars() {
    crate::install_surfaces();
    // TclOO is compiled in, so — like C Tcl's core — `package require tcl::oo`
    // resolves to the provided patchlevel and the `::oo` version variables are
    // seeded (oo.test's `package require tcl::oo 1.3.1` header + oo-0.9).
    assert_eq!(result("package require tcl::oo"), "1.3.1");
    assert_eq!(result("package require tcl::oo 1.0.3"), "1.3.1");
    assert_eq!(result("package present tcl::oo"), "1.3.1");
    assert_eq!(result("package versions tcl::oo"), "1.3.1");
    assert_eq!(result("set ::oo::version"), "1.3");
    assert_eq!(result("set ::oo::patchlevel"), "1.3.1");
    // The exact oo-0.9 shape: name present, and the patchlevel is a known version.
    assert_eq!(
        result(
            "list [lsearch -nocase -all -inline [package names] tcl::oo] \
             [package present tcl::oo] \
             [expr {$::oo::patchlevel in [package versions tcl::oo]}]"
        ),
        "tcl::oo 1.3.1 1"
    );
}

#[test]
fn tip558_core_property_slots() {
    crate::install_surfaces();
    // tclsh 9.0.4 ooProp-1.1: `-set` replaces; results are sorted + unique.
    assert_eq!(
        result(
            "oo::class create c {}\n\
             set r {}\n\
             lappend r [info class properties c] [info class properties c -writable]\n\
             oo::define c ::oo::configuresupport::readableproperties -set a b c\n\
             lappend r [info class properties c]\n\
             oo::define c ::oo::configuresupport::readableproperties -set f e d\n\
             lappend r [info class properties c]\n\
             oo::define c ::oo::configuresupport::readableproperties -set a a a\n\
             lappend r [info class properties c]\n\
             set r"
        ),
        "{} {} {a b c} {d e f} a"
    );
}

#[test]
fn tip558_property_slot_ops_and_writable() {
    crate::install_surfaces();
    // `-append` / `-remove` / `-clear`, plus the writable slot is independent.
    assert_eq!(
        result(
            "oo::class create c {}\n\
             oo::define c ::oo::configuresupport::readableproperties -set a b\n\
             oo::define c ::oo::configuresupport::readableproperties -append c\n\
             oo::define c ::oo::configuresupport::readableproperties -remove b\n\
             oo::define c ::oo::configuresupport::writableproperties -set w\n\
             list [info class properties c] [info class properties c -writable]"
        ),
        "{a c} w"
    );
}

#[test]
fn tip558_property_all_walks_superclasses() {
    crate::install_surfaces();
    // `-all` unions the readable properties up the class MRO.
    assert_eq!(
        result(
            "oo::class create base {}\n\
             oo::define base ::oo::configuresupport::readableproperties -set p q\n\
             oo::class create derived {superclass base}\n\
             oo::define derived ::oo::configuresupport::readableproperties -set r\n\
             list [info class properties derived] [info class properties derived -all]"
        ),
        "r {p q r}"
    );
}

// TIP 558 configurable layer: oo::configurable, property, configure

#[test]
fn tip558_configurable_configure_get_set_list() {
    crate::install_surfaces();
    // tclsh 9.0.4 ooProp-2.1 shape: configure lists readable props as `-name
    // value` (sorted), gets one, and sets writable ones.
    assert_eq!(
        result(
            "oo::configurable create Point {\n\
                 property x y\n\
                 constructor args { my configure -x 0 -y 0 {*}$args }\n\
             }\n\
             set p [Point new -x 3]\n\
             $p configure -y 4\n\
             list [$p configure -x] [$p configure] [info class properties Point -all]"
        ),
        "3 {-x 3 -y 4} {-x -y}"
    );
}

#[test]
fn tip558_configurable_inheritance_and_next() {
    crate::install_surfaces();
    // ooProp-2.2: a configurable subclass inherits its superclass's properties;
    // `next` chains constructors so all properties initialise.
    assert_eq!(
        result(
            "oo::configurable create Point {\n\
                 property x y\n\
                 constructor args { my configure -x 0 -y 0 {*}$args }\n\
             }\n\
             oo::configurable create 3DPoint {\n\
                 superclass Point\n\
                 property z\n\
                 constructor args { next -z 0 {*}$args }\n\
             }\n\
             set p [3DPoint new -x 3 -y 4 -z 5]\n\
             $p configure"
        ),
        "-x 3 -y 4 -z 5"
    );
}

#[test]
fn tip558_configurable_per_object_property() {
    crate::install_surfaces();
    // ooProp-2.3: `oo::objdefine … property` adds a per-instance property.
    assert_eq!(
        result(
            "oo::configurable create Point {\n\
                 property x y\n\
                 constructor args { my configure -x 0 -y 0 {*}$args }\n\
             }\n\
             set p [Point new -x 3 -y 4]\n\
             oo::objdefine $p property z\n\
             $p configure -z 5\n\
             $p configure"
        ),
        "-x 3 -y 4 -z 5"
    );
}

#[test]
fn tip558_configurable_kind_readable_and_writable() {
    crate::install_surfaces();
    // ooProp-2.7/2.8: `-kind writable` rejects reads; `-kind readable` rejects
    // writes, with C's exact directionality messages.
    let (ok, msg, _) = run(
        "oo::configurable create P { property x -kind writable; constructor {} {my configure -x 0} }\n\
         [P new] configure -x",
    );
    assert!(!ok);
    assert_eq!(msg, "property \"-x\" is write only");
    let (ok, msg, _) = run(
        "oo::configurable create P { property x -kind readable; constructor {} {variable x 1} }\n\
         [P new] configure -x 9",
    );
    assert!(!ok);
    assert_eq!(msg, "property \"-x\" is read only");
}

#[test]
fn tip558_configurable_bad_property() {
    crate::install_surfaces();
    // ooProp-2.4/2.5: an unknown property lists the valid ones (Oxford comma).
    let (ok, msg, _) = run("oo::configurable create Point { property x y }\n\
         [Point new] configure gorp");
    assert!(!ok);
    assert_eq!(msg, "bad property \"gorp\": must be -x or -y");
    let (ok, msg, _) = run("oo::configurable create Point { property x y z }\n\
         [Point new] configure gorp");
    assert!(!ok);
    assert_eq!(msg, "bad property \"gorp\": must be -x, -y, or -z");
}

/// `configure`'s property word is resolved by C's
/// `oo::configuresupport` through `tcl::prefix match -message property`, so an
/// abbreviation resolves and a word prefixing several — `""` and a lone `-`
/// included — is `ambiguous property`. This matched exactly and hand-joined
/// the enumeration.
///
/// tclsh 9.0.4 (`oo::configurable create Q { property yellow zed }`):
///   q configure -zz   -> bad property "-zz": must be -yellow or -zed
///   q configure {}    -> ambiguous property "": must be -yellow or -zed
///   q configure -     -> ambiguous property "-": must be -yellow or -zed
///   q configure -ye 1 -> {}      ;  q configure -ye -> 1
#[test]
fn tip558_configurable_property_abbreviates() {
    const MUST: &str = "must be -yellow or -zed";
    crate::install_surfaces();
    let setup = "oo::configurable create Q { property yellow zed\n\
                     constructor {} { my configure -yellow 0 -zed 0 } }\n\
                 set q [Q new]\n";
    let msg = |tail: &str| {
        let (ok, result, _) = run(&format!("{setup}$q configure {tail}"));
        assert!(!ok, "expected an error for `configure {tail}`");
        result
    };
    assert_eq!(msg("-zz"), format!("bad property \"-zz\": {MUST}"));
    assert_eq!(msg("{}"), format!("ambiguous property \"\": {MUST}"));
    assert_eq!(msg("-"), format!("ambiguous property \"-\": {MUST}"));
    // A unique prefix resolves — and the *canonical* property is written.
    assert_eq!(
        run(&format!("{setup}$q configure -ye 1\n$q configure -yellow")).1,
        "1"
    );
    assert_eq!(
        run(&format!("{setup}$q configure -ye 1\n$q configure -ye")).1,
        "1"
    );
}

/// The other half of `info object isa`'s dispatch: once the category
/// resolves, C checks an **exact** argument count per category
/// (`InfoObjectIsACmd`, tclOOInfo.c) — two trailing words for
/// `class`/`metaclass`/`object`, three for `mixin`/`typeof`. Resolving the
/// category by prefix without that second stage answers `0` for
/// `info object isa t $obj` (a missing class name) and `1` for
/// `info object isa ob $obj extra` (a word C refuses).
///
/// The noun is C's `Tcl_WrongNumArgs(interp, 2, objv, …)`, so it carries the
/// *resolved* category word — an index-typed argument prints as its table
/// entry, which is why `isa t o` reports `typeof`. The two-words-missing case
/// is checked before the category is resolved, so `info object isa object` is
/// the generic message.
///
/// tclsh 8.6.16 and 9.0.4, byte-identical:
///   info object isa               -> wrong # args: should be "info object isa
///                                    category objName ?arg ...?"
///   info object isa object        -> <same>
///   info object isa t o           -> wrong # args: should be "info object isa
///                                    typeof objName className"
///   info object isa ob o extra    -> … "info object isa object objName"
///   info object isa cl o extra    -> … "info object isa class objName"
///   info object isa metaclass o e -> … "info object isa metaclass objName"
///   info object isa mi o          -> … "info object isa mixin objName className"
///   info object isa mixin o C x   -> <same>
///   info object isa ty o C x      -> … "info object isa typeof objName className"
#[test]
fn info_object_isa_enforces_the_per_category_arity() {
    const SETUP: &str = "oo::class create C { method m {} {return 1} }\nC create o\n";
    const GENERIC: &str = "wrong # args: should be \"info object isa category objName ?arg ...?\"";
    crate::install_surfaces();
    let msg = |tail: &str| {
        let (ok, result, _) = run(&format!("{SETUP}{tail}"));
        assert!(!ok, "expected an error for {tail}");
        result
    };
    assert_eq!(msg("info object isa"), GENERIC);
    assert_eq!(msg("info object isa object"), GENERIC);
    for (tail, want) in [
        ("info object isa t o", "typeof objName className"),
        ("info object isa mi o", "mixin objName className"),
        ("info object isa mixin o C extra", "mixin objName className"),
        ("info object isa ty o C extra", "typeof objName className"),
        ("info object isa ob o extra", "object objName"),
        ("info object isa cl o extra", "class objName"),
        ("info object isa metaclass o extra", "metaclass objName"),
    ] {
        assert_eq!(
            msg(tail),
            format!("wrong # args: should be \"info object isa {want}\"")
        );
    }
    // The exact counts still answer.
    assert_eq!(
        run(&format!("{SETUP}info object isa object nosuchobj")).1,
        "0"
    );
    assert_eq!(run(&format!("{SETUP}info object isa typeof o C")).1, "1");
    assert_eq!(run(&format!("{SETUP}info object isa mixin o C")).1, "0");
}

/// `info object isa`'s category is a
/// `Tcl_GetIndexFromObj(…, "category", 0)` table (`tclOOInfo.c`), so `cl`/`ob`/
/// `t` abbreviate, `m` is ambiguous (metaclass/mixin), and the enumeration
/// keeps the Oxford comma the *method* lists drop.
///
/// tclsh 8.6.16 / 9.0.4:
///   info object isa x o  -> bad category "x": must be class, metaclass,
///                           mixin, object, or typeof
///   info object isa {} o -> ambiguous category "": must be <same>
///   info object isa m o  -> ambiguous category "m": must be <same>
///   info object isa cl o -> 0 ; ob o -> 1 ; me o -> 0 ; t o C -> 1
///   o x                  -> unknown method "x": must be destroy or m
#[test]
fn info_object_isa_category_resolves_like_tcl_get_index_from_obj() {
    const MUST: &str = "must be class, metaclass, mixin, object, or typeof";
    const SETUP: &str = "oo::class create C { method m {} {return 1} }\nC create o\n";
    crate::install_surfaces();
    let msg = |tail: &str| {
        let (ok, result, _) = run(&format!("{SETUP}{tail}"));
        assert!(!ok, "expected an error for {tail}");
        result
    };
    assert_eq!(
        msg("info object isa x o"),
        format!("bad category \"x\": {MUST}")
    );
    assert_eq!(
        msg("info object isa {} o"),
        format!("ambiguous category \"\": {MUST}")
    );
    assert_eq!(
        msg("info object isa m o"),
        format!("ambiguous category \"m\": {MUST}")
    );
    assert_eq!(run(&format!("{SETUP}info object isa cl o")).1, "0");
    assert_eq!(run(&format!("{SETUP}info object isa ob o")).1, "1");
    assert_eq!(run(&format!("{SETUP}info object isa me o")).1, "0");
    assert_eq!(run(&format!("{SETUP}info object isa t o C")).1, "1");
    // The method list keeps TclOO's own join, which drops the Oxford comma the
    // option tables above keep.
    //
    // tclsh 8.6.16 / 9.0.4:
    //   o3 zz -> unknown method "zz": must be a, b, c or destroy
    assert_eq!(msg("o x"), "unknown method \"x\": must be destroy or m");
    assert_eq!(msg("o {}"), "unknown method \"\": must be destroy or m");
    let (ok, four, _) = run(
        "oo::class create C3 { method a {} {}; method b {} {}; method c {} {} }\n\
         C3 create o3\no3 zz",
    );
    assert!(!ok);
    assert_eq!(four, "unknown method \"zz\": must be a, b, c or destroy");
}

#[test]
fn tip558_configurable_custom_get_set() {
    crate::install_surfaces();
    // ooProp-3.1: custom `-get`/`-set` bodies run as accessor methods over the
    // class's declared variable.
    assert_eq!(
        result(
            "oo::configurable create Point {\n\
                 variable xyz\n\
                 property x -get { return [lrepeat 3 $xyz] } -set { set xyz [expr {$value * 3}] }\n\
             }\n\
             set pt [Point new]\n\
             $pt configure -x 5\n\
             $pt configure -x"
        ),
        "15 15 15"
    );
}

#[test]
fn tip558_configurable_property_name_validation() {
    crate::install_surfaces();
    // ooProp-3.3..3.7: property names must be simple, dash-free, unqualified.
    for (spec, want) in [
        ("-x", "bad property name \"-x\": must not begin with -"),
        ("{x y}", "bad property name \"x y\": must be a simple word"),
        (
            "::x",
            "bad property name \"::x\": must not contain namespace separators",
        ),
        (
            "x(",
            "bad property name \"x(\": must not contain parentheses",
        ),
    ] {
        let (ok, msg, _) = run(&format!(
            "oo::configurable create P {{ superclass oo::object }}\n\
             oo::define P {{ property {spec} }}"
        ));
        assert!(!ok, "{spec} should error");
        assert_eq!(msg, want, "for property {spec}");
    }
}

#[test]
fn tip558_configurable_option_abbreviation() {
    crate::install_surfaces();
    // ooProp-3.14: `-k reada -g {…}` — option and kind abbreviation both resolve.
    assert_eq!(
        result(
            "oo::configurable create Point {\n\
                 superclass oo::object\n\
                 property x -k reada -g {return ok}\n\
             }\n\
             [Point new] configure -x"
        ),
        "ok"
    );
}

#[test]
fn tip558_property_and_info_options_match_tcl_prefix_diagnostics() {
    crate::install_surfaces();
    for (script, want) in [
        (
            "oo::configurable create P {property x -}",
            "ambiguous option \"-\": must be -get, -kind, or -set",
        ),
        (
            "oo::configurable create Q {property x -kind r}",
            "ambiguous kind \"r\": must be readable, readwrite, or writable",
        ),
    ] {
        let (ok, message, _) = run(script);
        assert!(!ok, "{script} should error");
        assert_eq!(message, want);
    }

    assert_eq!(
        result(
            "oo::configurable create C {property x}\n\
             set o [C new]\n\
             list [info class properties C -a] [info object properties $o -a]"
        ),
        "-x -x"
    );
    for (script, want) in [
        (
            "oo::configurable create C {property x}; info class properties C {}",
            "ambiguous option \"\": must be -all, -readable, or -writable",
        ),
        (
            "oo::configurable create C {property x}; set o [C new]; info object properties $o -",
            "ambiguous option \"-\": must be -all, -readable, or -writable",
        ),
    ] {
        let (ok, message, _) = run(script);
        assert!(!ok, "{script} should error");
        assert_eq!(message, want);
    }
}

#[test]
fn tip558_configurable_not_on_plain_class() {
    crate::install_surfaces();
    // ooProp T12/T28: `property` is not a command in a non-configurable define
    // body, but a plain subclass's *instances* still inherit `configure`.
    let (ok, msg, _) = run("oo::class create NC {}\noo::define NC { property x }");
    assert!(!ok);
    assert_eq!(msg, "invalid command name \"property\"");
    assert_eq!(
        result(
            "oo::configurable create P { property x; constructor {} {my configure -x 7} }\n\
             oo::class create Q { superclass P }\n\
             [Q new] configure -x"
        ),
        "7"
    );
}

#[test]
fn tip558_configurable_define_errorinfo_frame() {
    crate::install_surfaces();
    // ooProp-4.1: an error in a configurable define body carries the
    // definition-script context frame and the `TCL OO PROPERTY_FORMAT` code.
    assert_eq!(
        result(
            "oo::configurable create Point {superclass oo::object}\n\
             list [catch {oo::define Point {property -x}} msg opt] \
                  [dict get $opt -errorinfo] [dict get $opt -errorcode]"
        ),
        "1 {bad property name \"-x\": must not begin with -\n    \
            while executing\n\"property -x\"\n    \
            (in definition script for class \"::Point\" line 1)\n    \
            invoked from within\n\"oo::define Point {property -x}\"} \
         {TCL OO PROPERTY_FORMAT}"
    );
}

#[test]
fn destroying_a_class_cascades_to_instances_and_subclasses() {
    crate::install_surfaces();
    // tclsh 9.0.4: destroying a class destroys its instances and subclasses too,
    // so the names are free to reuse (the pattern every oo* -cleanup relies on).
    assert_eq!(
        result(
            "oo::class create parent {}\n\
             oo::class create child {superclass parent}\n\
             set inst [parent new]\n\
             parent destroy\n\
             list [info commands ::child] [info commands $inst] [info commands ::parent]"
        ),
        "{} {} {}"
    );
    // And the freed names can be recreated (the cross-test cleanup case every
    // oo* test file's -setup/-cleanup relies on).
    assert_eq!(
        result(
            "oo::class create parent {}\n\
             oo::class create child {superclass parent}\n\
             parent destroy\n\
             oo::class create child {superclass oo::object}\n\
             info commands ::child"
        ),
        "::child"
    );
}

#[test]
fn constructor_and_instance_variables() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> 3 4
    assert_eq!(
        result(
            "oo::class create Point { variable x y; constructor {ax ay} { set x $ax; set y $ay }; \
             method get {} { list $x $y } }; [Point new 3 4] get"
        ),
        "3 4"
    );
}

#[test]
fn create_with_explicit_name() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> hi
    assert_eq!(
        result("oo::class create C { method m {} {return hi} }; C create obj; obj m"),
        "hi"
    );
}

#[test]
fn instances_have_independent_state() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> 10 20
    assert_eq!(
        result(
            "oo::class create P { variable v; constructor {x} {set v $x}; method g {} {return $v} }; \
             P create a 10; P create b 20; list [a g] [b g]"
        ),
        "10 20"
    );
}

#[test]
fn empty_constructor_body_ignores_extra_args() {
    crate::install_surfaces();
    // tclsh 9.0.4: an empty constructor body installs no constructor, so extra
    // construction arguments are silently accepted.
    assert_eq!(
        result(
            "oo::class create C { constructor {a b} {} }; C create foo 1 2 3; info object isa object foo"
        ),
        "1"
    );
}

// Inheritance, next, nextto

#[test]
fn single_inheritance_next() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> derived->base
    assert_eq!(
        result(
            "oo::class create Base { method greet {} { return base } }; \
             oo::class create Derived { superclass Base; method greet {} { return derived->[next] } }; \
             [Derived new] greet"
        ),
        "derived->base"
    );
}

#[test]
fn multilevel_next_chain() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> d-m-base
    assert_eq!(
        result(
            "oo::class create B { method g {} {return base} }; \
             oo::class create M { superclass B; method g {} {return m-[next]} }; \
             oo::class create D { superclass M; method g {} {return d-[next]} }; \
             [D new] g"
        ),
        "d-m-base"
    );
}

#[test]
fn diamond_inheritance_linearisation() {
    crate::install_surfaces();
    // tclsh 9.0.4: keep-last linearisation defers the shared base A -> DBCA.
    assert_eq!(
        result(
            "oo::class create A { method m {} {return A} }; \
             oo::class create B { superclass A; method m {} {return B[next]} }; \
             oo::class create C { superclass A; method m {} {return C[next]} }; \
             oo::class create D { superclass B C; method m {} {return D[next]} }; \
             [D new] m"
        ),
        "DBCA"
    );
}

#[test]
fn nextto_resumes_at_named_class() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> C-A
    assert_eq!(
        result(
            "oo::class create A { method m {} {return A} }; \
             oo::class create B { superclass A; method m {} {return B} }; \
             oo::class create C { superclass A B; method m {} {return C-[nextto A]} }; \
             [C new] m"
        ),
        "C-A"
    );
}

#[test]
fn next_past_end_errors() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> no next method implementation
    let (ok, msg, _) = run("oo::class create C { method m {} { next } }; [C new] m");
    assert!(!ok);
    assert_eq!(msg, "no next method implementation");
}

#[test]
fn constructor_next_chains_to_superclass() {
    crate::install_surfaces();
    // tclsh 9.0.4: prints "B\nS", derived constructor runs after next.
    let (ok, _, out) = run("oo::class create Base { constructor {} {puts B} }; \
         oo::class create Sub { superclass Base; constructor {} {next; puts S} }; \
         Sub new");
    assert!(ok);
    assert_eq!(out, "B\nS\n");
}

// self / my

#[test]
fn self_returns_object_name() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> ::obj
    assert_eq!(
        result("oo::class create C { method who {} { return [self] } }; C create obj; obj who"),
        "::obj"
    );
}

#[test]
fn self_class_and_method() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> ::C minfo
    assert_eq!(
        result(
            "oo::class create C { method minfo {} { list [self class] [self method] } }; \
             C create obj; obj minfo"
        ),
        "::C minfo"
    );
}

#[test]
fn self_class_reports_declaring_class_via_inheritance() {
    crate::install_surfaces();
    // tclsh 9.0.4: the declaring class of an inherited method -> ::Base
    assert_eq!(
        result(
            "oo::class create Base { method whoami {} {return [self class]} }; \
             oo::class create Derived { superclass Base }; [Derived new] whoami"
        ),
        "::Base"
    );
}

#[test]
fn my_calls_unexported_method() {
    crate::install_surfaces();
    // tclsh 9.0.4: an uppercase-initial method is unexported; `my` reaches it.
    assert_eq!(
        result(
            "oo::class create C { method Helper {} {return secret}; method use {} {return [my Helper]} }; \
             [C new] use"
        ),
        "secret"
    );
    // But it is not publicly callable.
    let (ok, msg, _) = run("oo::class create C { method Helper {} {return h} }; [C new] Helper");
    assert!(!ok);
    assert_eq!(msg, "unknown method \"Helper\": must be destroy");
}

#[test]
fn my_variable_links_instance_state() {
    crate::install_surfaces();
    // tclsh 9.0.4: `my variable` links an instance variable into the method.
    assert_eq!(
        result(
            "oo::class create C { constructor {} {my variable v; set v 42}; \
             method g {} {my variable v; return $v} }; [C new] g"
        ),
        "42"
    );
}

#[test]
fn automatic_instance_variable_link_yields_to_a_formal_local() {
    crate::install_surfaces();
    // Exact Tcl 9.0.4 transcript. Declaring x as an instance variable does not
    // replace the method's already-bound formal x.
    assert_eq!(
        result("oo::class create C {variable x; method m {x} {return $x}}; [C new] m ARG"),
        "ARG"
    );

    // Explicit linking is different: it still reaches the shared upvar
    // collision check and refuses to replace the formal.
    let (ok, message, _) =
        run("oo::class create D {variable x; method m {x} {my variable x}}; [D new] m ARG");
    assert!(!ok);
    assert_eq!(message, "variable \"x\" already exists");
}

// Export / unexport, unknown-method errors

#[test]
fn export_default_is_lowercase_initial() {
    crate::install_surfaces();
    // tclsh 9.0.4: alpha (public) listed, _priv / Cap not -> lists exported set.
    let (ok, msg, _) = run(
        "oo::class create C { method beta {} {}; method alpha {} {}; method _priv {} {} }; \
         [C new] zzz",
    );
    assert!(!ok);
    assert_eq!(
        msg,
        "unknown method \"zzz\": must be alpha, beta or destroy"
    );
}

#[test]
fn unknown_method_receives_the_missing_name_and_its_arguments() {
    // tclsh 8.6.18 / 9.1.0: unknown:-sync:get k (retcl's `$r -sync get k`).
    assert_eq!(
        result(
            "oo::class create C { method unknown {m args} { return \"unknown:$m:$args\" } }; \
             set o [C new]; $o -sync get k"
        ),
        "unknown:-sync:get k"
    );
}

#[test]
fn my_unknown_without_a_handler_reports_its_first_argument() {
    // tclsh 8.6.18 / 9.1.0.
    let (ok, msg, _) = run("oo::class create E { method foo {} {} }; E create e; \
         oo::objdefine e method t {} { my unknown bar }; e t");
    assert!(!ok);
    assert_eq!(
        msg,
        "unknown method \"bar\": must be <cloned>, destroy, eval, foo, t, unknown, variable or varname"
    );
}

#[test]
fn unexport_hides_from_public_dispatch() {
    crate::install_surfaces();
    // tclsh 9.0.4: unexport removes public reachability -> catch returns 1.
    assert_eq!(
        result("oo::class create C { method m {} {return e}; unexport m }; catch {[C new] m}"),
        "1"
    );
}

#[test]
fn class_factory_names_in_unknown_error() {
    crate::install_surfaces();
    // tclsh 9.0.4: a class exposes create/new/destroy; oo::class hides new.
    let (_, msg, _) = run("oo::class new");
    assert_eq!(msg, "unknown method \"new\": must be create or destroy");
}

// Destruction

#[test]
fn destroy_runs_destructor_and_removes_command() {
    crate::install_surfaces();
    // tclsh 9.0.4: destructor prints, then the command is gone.
    let (ok, _, out) = run("oo::class create C { destructor {puts bye} }; C create o; o destroy");
    assert!(ok);
    assert_eq!(out, "bye\n");
}

#[test]
fn destructor_next_chains() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> "B-d\nD-d" wait: derived destructor calls next first.
    let (ok, _, out) = run("oo::class create B { destructor {puts B-d} }; \
         oo::class create D { superclass B; destructor {next; puts D-d} }; \
         D create o; o destroy");
    assert!(ok);
    assert_eq!(out, "B-d\nD-d\n");
}

#[test]
fn rename_preserves_object_and_class_identity() {
    crate::install_surfaces();
    // Tcl 9.0.4: object and class command names are mutable projections of
    // stable TclOO identities. Renaming the class changes the class reported
    // by existing instances, and deleting the renamed object runs its
    // destructor under the destination name.
    assert_eq!(
        result(
            "set log {}; \
             oo::class create C { \
               method who {} {self object}; \
               destructor {lappend ::log [self object]} \
             }; \
             C create x; rename x y; rename C M; \
             set before [list [y who] [info object class y]]; \
             rename y {}; \
             list $before [info object isa object y] $log"
        ),
        "{::y ::M} 0 ::y"
    );
}

#[test]
fn renamed_object_destroy_removes_the_destination_command() {
    crate::install_surfaces();
    // Exact Tcl 9.0.4 acceptance vector.
    assert_eq!(
        result("oo::object create ::a; rename ::a ::b; ::b destroy; info commands ::b"),
        ""
    );
}

#[test]
fn namespace_teardown_destroys_tcloo_commands() {
    crate::install_surfaces();
    // Tcl 9.0.4 destroys the object and class command implementations during
    // namespace teardown; the instance destructor still sees both identities.
    assert_eq!(
        result(
            "set log {}; \
             namespace eval N { \
               oo::class create C { \
                 destructor {lappend ::log [list D [self object] [self class]]} \
               }; \
               C create o \
             }; \
             namespace delete ::N; \
             list [info commands ::N::*] $log"
        ),
        "{} {{D ::N::o ::N::C}}"
    );
}

#[test]
fn retained_and_recreated_tcloo_commands_have_distinct_identity() {
    crate::install_surfaces();
    // Exact Tcl 9.0.4 oracle: a relative call in the retained frame
    // reaches the old object token while an absolute call reaches the live
    // same-spelled recreation; final old teardown leaves only the new object.
    assert_eq!(
        result(
            "set r [namespace eval N { \
               oo::class create C {method m {} {return OLD}}; \
               C create o; \
               proc p {} { \
                 namespace delete ::N; \
                 namespace eval ::N { \
                   oo::class create C {method m {} {return NEW}}; \
                   C create o \
                 }; \
                 set a [catch {o m} am]; \
                 set b [catch {::N::o m} bm]; \
                 list $a $am $b $bm [info commands o] [info commands ::N::o] \
               }; \
               p \
             }]; \
             set c [catch {::N::o m} cm]; \
             list $r $c $cm"
        ),
        "{0 OLD 0 NEW o ::N::o} 0 NEW"
    );
}

#[test]
fn replacing_tcloo_commands_runs_their_delete_lifecycle() {
    crate::install_surfaces();
    // Tcl_CreateObjCommand replacement fires the old object's destructor and
    // class replacement cascades through its instances before publishing the
    // new proc at that same command-table slot (Tcl 9.0.4).
    assert_eq!(
        result(
            "set log {}; \
             oo::class create C {destructor {lappend ::log [self object]}}; \
             C create x; \
             proc x {} {return NEW}; \
             list [x] [info object isa object ::x] $log"
        ),
        "NEW 0 ::x"
    );
    assert_eq!(
        result(
            "set log {}; \
             oo::class create C {destructor {lappend ::log [self object]}}; \
             C create x; \
             proc C {} {return CLASSNEW}; \
             list [C] [info object isa object ::x] \
                  [info object isa class ::C] $log"
        ),
        "CLASSNEW 0 0 ::x"
    );
}

#[test]
fn relative_qualified_object_publication_uses_the_resolved_slot() {
    crate::install_surfaces();
    // `b::y` is relative to `::a`; the raw written spelling is not the
    // command's display identity after resolution (Tcl 9.0.4).
    assert_eq!(
        result(
            "namespace eval a { \
               namespace eval b {}; \
               oo::object create b::y; \
               list [info commands b::y] [info commands ::a::b::y] \
                    [info object isa object b::y] \
             }"
        ),
        "::a::b::y ::a::b::y 1"
    );
}

#[test]
fn destroying_a_hidden_object_unlinks_its_hidden_command_token() {
    crate::install_surfaces();
    // Exact Tcl 9.0.4 oracle. Hiding is not a rename, so `self object` keeps
    // the original display name; destruction nevertheless follows the exact
    // hidden sidecar and makes the token unreachable.
    assert_eq!(
        result(
            "oo::class create C {method who {} {self object}}
             C create x
             interp hide {} x held
             set before [interp invokehidden {} held who]
             interp invokehidden {} held destroy
             list $before [info commands x] \
                  [catch {interp invokehidden {} held who} m] $m"
        ),
        "::x {} 1 {invalid hidden command name \"held\"}"
    );
}

#[test]
fn exposing_a_hidden_object_does_not_rename_its_public_identity() {
    crate::install_surfaces();
    // Hide/expose changes only the interpreter command-table location. It is
    // not a Tcl command rename, so methods and the destructor keep reporting
    // the object's original public name. Exact Tcl 9.0.4 oracle result.
    assert_eq!(
        result(
            "set log {}
             oo::class create C {
                 method who {} {self object}
                 destructor {lappend ::log [self object]}
             }
             C create x
             interp hide {} x held
             set before [list [interp invokehidden {} held who] \
                              [llength [info commands x]] [interp hidden {}]]
             interp expose {} held y
             set after [list [y who] [llength [info commands y]] \
                             [llength [interp hidden {}]]]
             y destroy
             list $before $after $log"
        ),
        "{::x 0 held} {::x 1 0} ::x"
    );
}

#[test]
fn retained_tcloo_self_destroy_retires_the_exact_command_token() {
    crate::install_surfaces();
    // A TclOO method can destroy its object or class after its owning
    // namespace has been unpublished but remains retained by this frame.
    // Lifecycle lookup uses the retained command generation, not the vanished
    // public namespace path. Exact Tcl 9.0.4 oracle results.
    assert_eq!(
        result(
            "namespace eval N {
                 oo::object create o
                 proc p {} {
                     namespace delete ::N
                     o destroy
                     list [info commands o] [catch {o} m] $m
                 }
             }
             ::N::p"
        ),
        "{} 1 {invalid command name \"o\"}"
    );
    assert_eq!(
        result(
            "namespace eval N {
                 oo::class create K {}
                 proc p {} {
                     namespace delete ::N
                     K destroy
                     list [info commands K] [catch {K} m] $m
                 }
             }
             ::N::p"
        ),
        "{} 1 {invalid command name \"K\"}"
    );
}

#[test]
fn colon_colliding_object_slots_keep_distinct_identity() {
    crate::install_surfaces();
    // The two object commands render identically as `::a:::b`, but occupy
    // distinct `(namespace token, simple name)` slots. All TclOO state stays
    // attached to the command token through rename and deletion.
    assert_eq!(
        result(
            "set log {}; \
             oo::class create C {destructor {lappend ::log [list [self object] [my side]]}}; \
             namespace eval {::a:} { \
               C create b; oo::objdefine b method side {} {return LEFT} \
             }; \
             namespace eval ::a { \
               C create :b; oo::objdefine :b method side {} {return RIGHT} \
             }; \
             set before [list \
               [namespace eval {::a:} {b side}] \
               [namespace eval ::a {:b side}]]; \
             namespace eval {::a:} {rename b left}; \
             namespace eval ::a {rename :b right}; \
             set after [list \
               [namespace eval {::a:} {left side}] \
               [namespace eval ::a {right side}]]; \
             namespace eval {::a:} {rename left {}}; \
             namespace eval ::a {rename right {}}; \
             list $before $after $log"
        ),
        "{LEFT RIGHT} {LEFT RIGHT} {{::a:::left LEFT} {::a::right RIGHT}}"
    );
}

// oo::define / oo::objdefine

#[test]
fn oo_define_adds_method_later() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> added
    assert_eq!(
        result("oo::class create C {}; oo::define C method m {} { return added }; [C new] m"),
        "added"
    );
}

#[test]
fn oo_objdefine_per_instance_method() {
    crate::install_surfaces();
    // tclsh 9.0.4: a per-object method on one instance only -> only
    assert_eq!(
        result(
            "oo::class create C {}; set o [C new]; oo::objdefine $o method solo {} { return only }; $o solo"
        ),
        "only"
    );
}

#[test]
fn oo_define_change_superclass() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> a
    assert_eq!(
        result(
            "oo::class create A { method m {} {return a} }; oo::class create B {}; oo::define B superclass A; [B new] m"
        ),
        "a"
    );
}

// Method-context commands outside a method

#[test]
fn context_commands_outside_method_are_invalid() {
    crate::install_surfaces();
    // tclsh 9.0.4: self/my/next/nextto are only defined inside a method body.
    for cmd in ["self", "my", "next", "nextto"] {
        let (ok, msg, _) = run(&format!("catch {{{cmd}}} e; set e"));
        assert!(ok);
        assert_eq!(
            msg,
            format!("invalid command name \"{cmd}\""),
            "cmd = {cmd}"
        );
    }
}

// info object / info class

#[test]
fn info_object_class_and_isa() {
    crate::install_surfaces();
    // tclsh 9.0.4.
    assert_eq!(
        result(
            "oo::class create B {}; oo::class create S { superclass B }; S create o; info object class o"
        ),
        "::S"
    );
    assert_eq!(
        result(
            "oo::class create B {}; oo::class create S { superclass B }; S create o; info object isa typeof o B"
        ),
        "1"
    );
    assert_eq!(
        result("oo::class create C {}; info object isa object [C new]"),
        "1"
    );
}

#[test]
fn info_class_introspection() {
    crate::install_surfaces();
    // tclsh 9.0.4.
    assert_eq!(
        result(
            "oo::class create B {}; oo::class create D { superclass B; method x {} {} }; info class superclasses D"
        ),
        "::B"
    );
    assert_eq!(
        result("oo::class create C {}; C create a; C create b; lsort [info class instances C]"),
        "::a ::b"
    );
    assert_eq!(
        result(
            "oo::class create C { variable x y; constructor {a b} {set x $a; set y $b} }; info class constructor C"
        ),
        "{a b} {set x $a; set y $b}"
    );
}

#[test]
fn info_class_methods_lists_only_exported() {
    crate::install_surfaces();
    // tclsh 9.0.4: `info class methods` (no -private) lists exported only.
    assert_eq!(
        result("oo::class create C { method a {} {}; method B {} {} }; info class methods C"),
        "a"
    );
}

// forward, mixin

#[test]
fn forward_delegates_to_prefix() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> 5
    assert_eq!(
        result("oo::class create C { forward len string length }; [C new] len hello"),
        "5"
    );
}

#[test]
fn bodyless_forward_needs_no_runtime_procedure_compiler() {
    crate::install_surfaces();
    let (ok, value) = run_without_compiler(
        "oo::class create C; oo::define C forward len string length; C create o; o len hello",
    );
    assert!(ok, "forward failed without compiler: {value}");
    assert_eq!(value, "5");
}

#[test]
fn forward_requires_a_target_command() {
    crate::install_surfaces();
    let (ok, value, _) = run("oo::class create C {forward missing}");
    assert!(!ok);
    assert_eq!(
        value,
        "wrong # args: should be \"forward name cmdName ?arg ...?\""
    );
}

#[test]
fn mixin_adds_methods() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> mixed
    assert_eq!(
        result(
            "oo::class create Mix { method extra {} {return mixed} }; \
             oo::class create Base {}; oo::define Base mixin Mix; [Base new] extra"
        ),
        "mixed"
    );
}

// A realistic object: a stack

#[test]
fn realistic_stack_object() {
    crate::install_surfaces();
    // tclsh 9.0.4: -> 2 b 1
    assert_eq!(
        result(
            "oo::class create Stack { \
               variable items; \
               constructor {} {set items {}}; \
               method push {x} {lappend items $x}; \
               method pop {} {set r [lindex $items end]; set items [lrange $items 0 end-1]; return $r}; \
               method size {} {llength $items} \
             }; \
             set s [Stack new]; $s push a; $s push b; list [$s size] [$s pop] [$s size]"
        ),
        "2 b 1"
    );
}

// Recursive method dispatch: native-stack safety.

/// A recursive method call (or `next`/mixin chain) is a genuine native Rust
/// call per level (`TclOO` method dispatch bypasses the proc trampoline that
/// makes ordinary recursive `proc` calls native-stack-free) — empirically,
/// unguarded recursion overflowed the native stack (SIGABRT) between depth
/// 45 and 48 on a 2 MiB thread (`cargo test`'s per-test default).
/// `OO_DISPATCH_DEPTH_LIMIT` (20) now turns that into a catchable error
/// well before the crash floor.
#[test]
fn deeply_recursive_method_errors_instead_of_crashing() {
    crate::install_surfaces();
    let (ok, res, _) = run("oo::class create C { \
           method go {n} { if {$n <= 0} { return done }; return [my go [expr {$n-1}]] } \
         }; \
         C create obj; obj go 1000");
    assert!(!ok, "expected a catchable error, got {res:?}");
    assert!(
        res.contains("too many nested evaluations"),
        "unexpected error: {res:?}"
    );
}

/// Method recursion right at `OO_DISPATCH_DEPTH_LIMIT` (20) on an explicit
/// 2 MiB thread, so `RUST_MIN_STACK` cannot hide a regression. One level used
/// to cost about 196 KB of native stack in a debug build (the whole opcode
/// match's frame and the method-preparation locals stayed live across the
/// nested call), so depth 10 overflowed before the limit could fire. Exactly
/// 20 nested method calls complete; the 21st is the catchable error.
#[test]
fn recursion_at_the_oo_dispatch_limit_fits_a_two_mib_thread() {
    crate::install_surfaces();
    let outcome = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            result(
                "oo::class create C { \
                   method go {n} { if {$n <= 1} { return done }; return [my go [expr {$n-1}]] } \
                 }; \
                 C create obj; \
                 list [catch {obj go 20} a] $a [catch {obj go 21} b] $b",
            )
        })
        .expect("spawn a 2 MiB thread")
        .join()
        .expect("recursion to the limit must not overflow a 2 MiB stack");
    assert_eq!(
        outcome,
        "0 done 1 {too many nested evaluations (infinite loop?)}"
    );
}

/// Recursion that re-enters the interpreter from inside a non-invoking
/// instruction, on an explicit 2 MiB thread: a variable write trace fired by
/// a compiled `set` (`STORE_*`), and a user math function called from a
/// compiled `expr`. Both run guest code natively while the instruction is
/// still executing, so the frame of the instruction's arm stays on the
/// stack for every level. tclsh 9.0.4 and 8.6.16 print `0 done 19`, `20`
/// and `19` for the three runs; a method nested past
/// `OO_DISPATCH_DEPTH_LIMIT` (20) is this VM's catchable refusal.
#[test]
fn recursion_through_a_trace_or_math_function_fits_a_two_mib_thread() {
    crate::install_surfaces();
    let outcome = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            result(
                "oo::class create C { \
                   method go {n args} { \
                     if {$n <= 1} { return done }; \
                     incr ::depth; \
                     trace add variable ::v$n write [list [self] go [expr {$n-1}]]; \
                     set ::v$n 1; \
                     return done \
                   }; \
                   method walk {n} { expr {down($n-1) + 1} } \
                 }; \
                 C create obj; \
                 proc ::tcl::mathfunc::down {n} { \
                   if {$n <= 1} { return 1 }; \
                   return [obj walk $n] \
                 }; \
                 proc bump {n} { \
                   if {$n > 1} { \
                     incr ::d; \
                     trace add variable ::w$n write [list fire $n]; \
                     set ::w$n 1 \
                   } \
                 }; \
                 proc fire {n args} { bump [expr {$n-1}] }; \
                 set depth 0; set d 0; \
                 set traced [list [catch {obj go 20} a] $a $depth]; \
                 set refused [catch {obj go 21} b]; \
                 bump 20; \
                 list $traced [obj walk 20] $d $refused [string match {*too many nested evaluations*} $b]",
            )
        })
        .expect("spawn a 2 MiB thread")
        .join()
        .expect("recursion through a trace or math function must not overflow a 2 MiB stack");
    assert_eq!(outcome, "{0 done 19} 20 19 1 1");
}

/// A moderately recursive method (well under `OO_DISPATCH_DEPTH_LIMIT`)
/// still runs normally — the safety net must not fire on realistic
/// recursion depths.
#[test]
fn moderately_recursive_method_still_runs() {
    crate::install_surfaces();
    assert_eq!(
        result(
            "oo::class create C { \
               method go {n} { if {$n <= 0} { return done }; return [my go [expr {$n-1}]] } \
             }; \
             C create obj; obj go 10"
        ),
        "done"
    );
}

// Generated object names.

/// `new` names its object `::oo::ObjN` whatever namespace it runs in — an
/// object's method, a namespaced proc, `namespace eval`, or the global level —
/// while `create` with a relative name still resolves against the current
/// namespace (the calling object's namespace inside a method). The counter is
/// normalised to `ObjN`. Identical under tclsh 8.6.18, 9.0.4 and 9.1.0.
const GENERATED_NAMES: &str = r#"oo::class create Meta { superclass oo::class }
oo::class create Stmt { method execute {} { return ok } }
oo::class create Conn {
    method prepare {} { return [Stmt new] }
    method named {} { return [Stmt create rel] }
    method namedq {} { return [Stmt create ::abs] }
    method meta {} { return [Meta new] }
}
proc tag {o} { regsub -all {Obj[0-9]+} $o ObjN }
set c [Conn new]
set s [$c prepare]
puts [tag $s]:[$s execute]:[info object isa object $s]
$s destroy
puts [catch {$s execute} e]:[tag $e]
set r [$c named]
puts [expr {$r eq "[info object namespace $c]::rel"}]:[tag $r]:[$r execute]
puts [$c namedq]:[::abs execute]
set m [$c meta]
puts [tag $m]:[info object isa class $m]
namespace eval ::app { proc mk {} { return [::Stmt new] }; proc mkn {} { return [::Stmt create local] } }
set p [::app::mk]
puts [tag $p]:[$p execute]
puts [::app::mkn]:[::app::local execute]
puts [tag [Stmt new]]
puts [Stmt create top]
namespace eval ::app { puts [tag [::Stmt new]]:[::Stmt create inns] }
"#;

const GENERATED_NAMES_WANT: &str = "::oo::ObjN:ok:1\n\
    1:invalid command name \"::oo::ObjN\"\n\
    1:::oo::ObjN::rel:ok\n\
    ::abs:ok\n\
    ::oo::ObjN:1\n\
    ::oo::ObjN:ok\n\
    ::app::local:ok\n\
    ::oo::ObjN\n\
    ::top\n\
    ::oo::ObjN:::app::inns";

#[test]
fn new_names_objects_absolutely_from_any_namespace() {
    crate::install_surfaces();
    let (ok, res, out) = run(GENERATED_NAMES);
    assert!(ok, "script errored: {res}");
    assert_eq!(out.trim(), GENERATED_NAMES_WANT);
}

#[test]
fn generated_name_vectors_match_each_tclsh() {
    crate::install_surfaces();
    for release in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let Some(tclsh) = tcl_test_support::witness_tclsh(release) else {
            continue;
        };
        let out = tcl_test_support::run_script(&tclsh.path, GENERATED_NAMES.as_bytes())
            .expect("run tclsh")
            .stdout;
        assert_eq!(
            String::from_utf8_lossy(&out).trim(),
            GENERATED_NAMES_WANT,
            "[tclsh {release:?}]"
        );
    }
}
