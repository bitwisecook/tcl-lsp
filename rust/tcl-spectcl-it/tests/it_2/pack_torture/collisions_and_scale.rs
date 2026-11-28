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

//! Duplicate declarations, cross-pack claims, builtin redefinition, and loading many or very large packs.

use super::*;

/// A command declared twice — in one file and across two files of the same
/// pack — is a notice with the first definition winning, never a silent
/// overwrite.
#[test]
fn duplicate_command_declarations_are_reported_and_the_first_wins() {
    crate::install_surfaces();
    let root = scratch("dupes");

    // Within one file.
    let single = write_pack(
        &root,
        "single.tclspec",
        "speclib dupes 1.1 {\n\
        \x20 command dupes::twice { arity 1 hover { summary {First.} } }\n\
        \x20 command dupes::twice { arity 9 hover { summary {Second.} } }\n\
        }\n",
    );
    let set = load_files(&[single]);
    let merged = set
        .packs
        .iter()
        .find(|p| p.name == "dupes")
        .expect("the pack");
    let twice = merged.command("dupes::twice").expect("one survivor");
    assert_eq!(
        twice.spec.arity.min, 1,
        "the first declaration wins, not the last"
    );
    assert_eq!(
        merged
            .commands
            .iter()
            .filter(|c| c.spec.name == "dupes::twice")
            .count(),
        1,
        "the duplicate must not be installed twice"
    );
    // The notice lands on the *ignored* declaration (line 3 here), not on the
    // file's first line, and does not send the reader to the path they already
    // have open.
    let in_file = set
        .notices
        .iter()
        .find(|n| n.message.contains("already defined"))
        .expect("the in-file duplicate must be reported");
    assert_eq!(
        in_file.line, 3,
        "the squiggle belongs on the duplicate the author can delete, got line {}",
        in_file.line
    );
    assert!(
        in_file.message.contains("on line 2 of this file"),
        "an in-file duplicate must name the winning line, not the path: {}",
        in_file.message
    );

    // Across two files of one pack.
    let a = write_pack(
        &root,
        "a-first.tclspec",
        "speclib dupes2 1.1 {\n  command dupes2::twice { arity 1 }\n}\n",
    );
    let b = write_pack(
        &root,
        "b-second.tclspec",
        "speclib dupes2 1.1 {\n  command dupes2::twice { arity 9 }\n}\n",
    );
    let set = load_files(&[a, b]);
    let merged = set
        .packs
        .iter()
        .find(|p| p.name == "dupes2")
        .expect("the merged pack");
    assert_eq!(
        merged
            .commands
            .iter()
            .filter(|c| c.spec.name == "dupes2::twice")
            .count(),
        1,
        "a cross-file duplicate must not be installed twice"
    );
    assert_eq!(
        merged
            .command("dupes2::twice")
            .expect("survivor")
            .spec
            .arity
            .min,
        1,
        "merge order is sorted path order, so `a-first` wins"
    );
    let cross_file = set
        .notices
        .iter()
        .find(|n| n.message.contains("already defined in pack"))
        .expect("the cross-file duplicate must be reported");
    assert!(
        cross_file.message.contains("a-first.tclspec:2"),
        "a cross-file duplicate names the winning file *and* line: {}",
        cross_file.message
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Two *different* packs claiming the same command name: both load, and
/// installation picks one deterministically rather than corrupting the
/// registry.
#[test]
fn two_packs_claiming_one_command_install_deterministically() {
    crate::install_surfaces();
    let root = scratch("cross-pack-claim");
    let a = write_pack(
        &root,
        "alpha.tclspec",
        "speclib alpha 1.1 {\n  command shared::cmd { arity 1 hover { summary {Alpha.} } }\n}\n",
    );
    let b = write_pack(
        &root,
        "beta.tclspec",
        "speclib beta 1.1 {\n  command shared::cmd { arity 4 hover { summary {Beta.} } }\n}\n",
    );
    let set = load_files(&[a, b]);
    assert_eq!(set.packs.len(), 2, "two distinct packs, both loaded");

    let installed = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    let spec = installed
        .get("shared::cmd")
        .expect("the contested command must reach the registry exactly once");
    assert!(
        installed
            .command_names()
            .filter(|n| *n == "shared::cmd")
            .count()
            == 1,
        "a contested name must not be enumerable twice — completion would show a duplicate"
    );

    // Same inputs, same winner: repeat the whole install and compare.
    let again = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    assert_eq!(
        spec.arity,
        again.get("shared::cmd").expect("still there").arity,
        "which pack wins a contested command must be deterministic"
    );

    // Deterministic is not enough on its own — the losing author has to be
    // told, on their own declaration.
    let notice = set
        .notices
        .iter()
        .find(|n| n.message.contains("is already declared by pack"))
        .expect("a cross-pack command collision must be reported");
    assert!(
        notice.path.ends_with("beta.tclspec") && notice.line == 2,
        "the notice belongs on the declaration that lost, got {}:{}",
        notice.path.display(),
        notice.line
    );
    assert!(
        notice.message.contains("`alpha`") && notice.message.contains("-override"),
        "and must name the winner and the way out: {}",
        notice.message
    );
    assert_eq!(spec.arity.min, 1, "`alpha` is the winner the notice names");

    let _ = std::fs::remove_dir_all(&root);
}

/// The `-override` direction of the same collision: the later pack wins, and
/// the notice moves to the declaration it displaced.
///
/// The notice must track the install, not a fixed idea of who wins — otherwise
/// it would tell the author the opposite of what the registry did.
#[test]
fn a_cross_pack_override_reports_on_the_declaration_it_replaces() {
    crate::install_surfaces();
    let root = scratch("cross-pack-override");
    let a = write_pack(
        &root,
        "alpha.tclspec",
        "speclib alpha 1.1 {\n  command shared::cmd { arity 1 }\n}\n",
    );
    let b = write_pack(
        &root,
        "beta.tclspec",
        "speclib beta 1.1 {\n  command shared::cmd -override { arity 4 }\n}\n",
    );
    let set = load_files(&[a, b]);

    let installed = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    assert_eq!(
        installed.get("shared::cmd").expect("installed").arity.min,
        4,
        "`-override` makes the later pack win"
    );

    let notice = set
        .notices
        .iter()
        .find(|n| n.message.contains("with `-override`"))
        .expect("the replacement must be reported");
    assert!(
        notice.path.ends_with("alpha.tclspec"),
        "the notice belongs on the declaration that was replaced, got {}",
        notice.path.display()
    );
    assert!(
        notice.message.contains("`beta`"),
        "and must name who replaced it: {}",
        notice.message
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Two packs declaring the same name for **different vendor packages** are not
/// a collision, and must not be reported.
///
/// This is the false positive that matters: the six shipped EDA loadables all
/// declare `report_timing`, and `install_into`'s vendor gate means no profile
/// ever admits two of them. A collision check that ignored the gate would put
/// a dozen warnings on the packs tcl-lsp itself ships.
#[test]
fn different_vendor_packages_declaring_one_name_is_not_a_collision() {
    crate::install_surfaces();
    let root = scratch("vendor-gate");
    let a = write_pack(
        &root,
        "vendor-a.tclspec",
        "speclib vendora 1.1 {\n\
        \x20 command vendor::report_timing {\n\
        \x20   arity 1\n\
        \x20   required_package cadence-genus\n\
        \x20 }\n\
        }\n",
    );
    let b = write_pack(
        &root,
        "vendor-b.tclspec",
        "speclib vendorb 1.1 {\n\
        \x20 command vendor::report_timing {\n\
        \x20   arity 4\n\
        \x20   required_package synopsys\n\
        \x20 }\n\
        }\n",
    );
    let set = load_files(&[a, b]);

    assert!(
        !set.notices
            .iter()
            .any(|n| n.message.contains("is already declared by pack")),
        "two vendors that never share a profile do not collide: {:#?}",
        set.notices
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Two packs claiming the same `file_extension`: the owner invariant says one
/// owner per extension, so the set must resolve to exactly one.
#[test]
fn one_owner_per_file_extension_across_packs() {
    crate::install_surfaces();
    let root = scratch("extension-owners");
    let a = write_pack(
        &root,
        "alpha.tclspec",
        "speclib alpha 1.1 {\n\
        \x20 file_extension shr -name {Alpha's} -dialect tcl9.0\n\
        \x20 command alpha::cmd { arity 1 }\n\
        }\n",
    );
    let b = write_pack(
        &root,
        "beta.tclspec",
        "speclib beta 1.1 {\n\
        \x20 file_extension shr -name {Beta's} -dialect tcl8.6\n\
        \x20 command beta::cmd { arity 1 }\n\
        }\n",
    );
    let set = load_files(&[a, b]);

    let owners: Vec<(String, &'static str)> = set.extension_dialects();
    let shr: Vec<_> = owners.iter().filter(|(ext, _)| ext == "shr").collect();
    assert_eq!(
        shr.len(),
        1,
        "one extension has exactly one owner: {owners:?}"
    );
    assert_eq!(shr[0].1, "tcl9.0", "the first pack in name order owns it");

    // And the pack that lost the extension is told, on the row it declared.
    // This matters more than the command case: an extension
    // routed to the wrong dialect mis-lexes every file of that type.
    let notice = set
        .notices
        .iter()
        .find(|n| n.message.contains("is already claimed by pack"))
        .expect("the extension collision must be reported");
    assert!(
        notice.path.ends_with("beta.tclspec") && notice.line == 2,
        "the notice belongs on the losing `file_extension` row, got {}:{}",
        notice.path.display(),
        notice.line
    );
    assert!(
        notice.message.contains("`alpha`") && notice.message.contains("tcl9.0"),
        "and must name the owner and the routing that won: {}",
        notice.message
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A pack redefining a shipped builtin does not change it unless it says
/// `-override`, and either way the outcome is reported.
#[test]
fn a_pack_redefining_a_builtin_reports_and_does_not_silently_win() {
    crate::install_surfaces();
    let root = scratch("builtin-clash");
    let path = write_pack(
        &root,
        "clash.tclspec",
        "speclib clash 1.1 {\n\
        \x20 command lsort { arity 1 hover { summary {Not the real lsort.} } }\n\
        }\n",
    );
    let set = load_files(&[path]);

    let plain = tcl_registry::model::static_context_for("tcl9.1").commands();
    let with_packs = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    let shipped = plain.get("lsort").expect("`lsort` is shipped");
    let after = with_packs.get("lsort").expect("`lsort` is still there");
    assert_eq!(
        shipped.arity, after.arity,
        "a pack without `-override` must not change a shipped command"
    );

    let collisions = pack::collision_notices(&set, &with_packs);
    assert!(
        collisions.iter().any(|n| n.message.contains("lsort")),
        "the collision must be reported: {collisions:#?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

// Axis 2 — scale

/// A generated pack with thousands of commands loads, installs, and stays
/// queryable in bounded time.
///
/// The budget is deliberately loose — this is a stability gate, not a
/// benchmark, and it runs on whatever CI hardware is going. What it catches is
/// a quadratic: `merge_group`'s duplicate detection, `install`'s insertion, and
/// the registry's own name lookup all have to be sub-quadratic for a pack this
/// size to be usable at all.
#[test]
fn a_pack_with_thousands_of_commands_loads_and_installs() {
    const COMMANDS: usize = 4_000;
    crate::install_surfaces();

    let mut source = String::from("speclib bulk 1.1 {\n");
    for i in 0..COMMANDS {
        let _ = write!(
            source,
            "  command bulk::cmd{i} {{\n\
             \x20   arity 2\n\
             \x20   arg 0 -role Value\n\
             \x20   option -opt{i} -detail {{Option {i}.}}\n\
             \x20   subcommand sub{i} {{ arity 0 }}\n\
             \x20   hover {{ summary {{Command {i}.}} }}\n\
             \x20 }}\n"
        );
    }
    source.push_str("}\n");

    let root = scratch("bulk");
    let path = write_pack(&root, "bulk.tclspec", &source);

    let started = Instant::now();
    let set = within("bulk-load", Duration::from_mins(3), move || {
        load_files(&[path])
    });
    let load_time = started.elapsed();

    let merged = set
        .packs
        .iter()
        .find(|p| p.name == "bulk")
        .expect("the pack");
    assert_eq!(merged.commands.len(), COMMANDS, "every command must load");
    assert!(
        set.notices.is_empty(),
        "a well-formed bulk pack must produce no notices: {:#?}",
        &set.notices[..set.notices.len().min(5)]
    );

    let started = Instant::now();
    let installed = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    let install_time = started.elapsed();

    for i in [0usize, COMMANDS / 2, COMMANDS - 1] {
        assert!(
            installed.get(&format!("bulk::cmd{i}")).is_some(),
            "`bulk::cmd{i}` did not reach the registry"
        );
    }
    let enumerated = installed
        .command_names()
        .filter(|n| n.starts_with("bulk::cmd"))
        .count();
    assert_eq!(
        enumerated, COMMANDS,
        "every bulk command must be enumerable, or completion silently loses them"
    );

    eprintln!("bulk: {COMMANDS} commands loaded in {load_time:?}, installed in {install_time:?}");
    assert!(
        load_time < Duration::from_mins(2),
        "loading {COMMANDS} commands took {load_time:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Many packs at once — one file each — discover, merge, and install without a
/// blowup in either time or notices.
#[test]
fn many_packs_at_once_load_together() {
    const PACKS: usize = 200;
    crate::install_surfaces();

    let root = scratch("many-packs");
    for i in 0..PACKS {
        write_pack(
            &root,
            &format!("pack{i:03}.tclspec"),
            &format!("speclib many{i} 1.1 {{\n  command many{i}::cmd {{ arity 1 }}\n}}\n"),
        );
    }

    let started = Instant::now();
    let root_for_load = root.clone();
    let set = within("many-packs", Duration::from_mins(3), move || {
        load_workspace(&root_for_load)
    });
    let elapsed = started.elapsed();

    assert_eq!(set.packs.len(), PACKS, "every pack must be discovered");
    assert!(
        set.notices.is_empty(),
        "well-formed packs produce no notices: {:#?}",
        &set.notices[..set.notices.len().min(5)]
    );
    eprintln!("{PACKS} packs loaded in {elapsed:?}");

    let installed = tcl_spectcl::install::registry_for_dialect_with_packs("tcl9.1", &set);
    for i in [0usize, PACKS / 2, PACKS - 1] {
        assert!(
            installed.get(&format!("many{i}::cmd")).is_some(),
            "`many{i}::cmd` did not reach the registry"
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}

/// One malformed pack among many good ones costs only itself.
///
/// This is the containment property that matters most in a real workspace: a
/// user editing one `.tclspec` must not lose the commands every *other* pack
/// declares while their file is mid-keystroke.
#[test]
fn one_broken_pack_does_not_cost_the_others() {
    crate::install_surfaces();
    let root = scratch("broken-neighbour");
    for i in 0..20 {
        write_pack(
            &root,
            &format!("good{i:02}.tclspec"),
            &format!("speclib good{i} 1.1 {{\n  command good{i}::cmd {{ arity 1 }}\n}}\n"),
        );
    }
    write_pack(&root, "broken.tclspec", "speclib broken 1.1 {\n  command ");
    write_pack(&root, "empty.tclspec", "");
    write_pack(&root, "brace.tclspec", "{");

    let set = load_workspace(&root);
    for i in 0..20 {
        assert!(
            set.packs.iter().any(|p| p.name == format!("good{i}")),
            "`good{i}` was lost to a broken neighbour: {:?}",
            set.packs.iter().map(|p| &p.name).collect::<Vec<_>>()
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}
